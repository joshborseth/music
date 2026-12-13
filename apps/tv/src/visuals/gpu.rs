//! Draws the visuals with OpenGL ES 3, under the app's own UI.
//!
//! Slint paints the UI with Skia on the same OpenGL context and calls us
//! just before it does (the rendering notifier), with the screen cleared.
//! Skia remembers what it last bound and is not told about our calls, so
//! every piece of GL state we touch is saved first and put back after.
//!
//! The passes, each a fragment shader from `shaders/`:
//! 1. Each scene showing draws into its own pair of textures at a reduced
//!    size, reading its last frame from the other (trails, ink, echoes).
//!    While one scene takes over from another, only the one coming in
//!    draws; the one leaving keeps its last frame, frozen, so a change of
//!    scene costs no more than one scene (`transition.rs`). A scene's mesh
//!    layers (`scenes.rs`) go on top, into the same target: Skyline's towers
//!    over its sky, Lasers' beams over the haze. Swarm and Coral first run a
//!    simulation on the GPU, in integer textures (`sims.rs`), and Swarm
//!    adds its particles on top as points. Diorama draws its relief first,
//!    with a depth buffer, and its backdrop behind it.
//! 2. The bright parts are cut out at an eighth of the scenes' size
//!    (`bright.glsl`) and blurred there in one pass (`blur.glsl`): the glow,
//!    drawn over a thirty-second as many pixels as a scene.
//! 3. `final.glsl` destroys the frozen scene (shatters, melts, rushes
//!    through, datamoshes, or wipes it) to show the next, and adds the
//!    glow, the camera tricks, the build-ups and landings, the tone,
//!    the vignette, and the shade the app's words need,
//!    into a picture the scenes' size. A shatter first works out its
//!    shards once (`shards.glsl`); a datamosh also writes the frozen frame
//!    back, dragged a step on, as a second output, so its smears build up.
//! 4. `present.glsl` stretches the picture to the screen, with a fine
//!    grain. It is the only pass at the screen's size, and reads one pixel
//!    for each it draws: a full-size pass costs as much as a whole scene on
//!    a small TV GPU, so everything that can be is done at the scenes'
//!    size, where a pixel costs a half to a fifth of one at the screen's.
//!
//! Each scene's size follows the TV (`sizing.rs`): it shrinks when its
//! frames come late, or steadily under 60 a second, and settles on the
//! largest size it can hold.
//!
//! Every pass covers its whole target, and says so before it draws
//! (`begin_pass`): a tiled GPU like the TV's Mali then skips loading the
//! target's old pixels from memory, a full read of it each time.

use std::collections::HashMap;
use std::sync::Arc;

use glow::HasContext;

use super::diorama::{self, Camera, Depth, Shatter};
use super::director::{MONTAGE, SCENES, Shot, Showing, scene_index};
use super::film::{Picture, Player};
use super::look::{COVER_SIDE, Cover, Mood, Palette};
use super::montage::{Cutter, MontageAtlas, MontageShot};
use super::motion::{Motion, Screen, hash, hit, unit};
use super::music::{
    AHEAD_BEHIND, AHEAD_ROWS, BANDS, HISTORY_ROWS, LEVELS, Listener, Music, SCORE_COLUMNS, WAVE,
};
use super::orrery;
use super::scenes::{Blend, Layer, SceneSpec};
use super::sims::Sims;
use super::sizing::{self, Change, Seen, Sizing};
use super::transition::{SceneChange, TRANSITIONS};

pub(super) const COMMON: &str = include_str!("shaders/common.glsl");
pub(super) const FRAGMENT: &str = include_str!("shaders/fragment.glsl");
pub(super) const HELPERS: &str = include_str!("shaders/helpers.glsl");
pub(super) const FULLSCREEN: &str = include_str!("shaders/fullscreen.vert");
/// What comes before a mesh layer's own vertex and fragment shaders
/// (`scenes::Layer`), after `common.glsl` and, for the vertex shader,
/// `helpers.glsl`.
const LAYER_VERTEX: &str = include_str!("shaders/layer_vertex.glsl");
const LAYER_FRAGMENT: &str = include_str!("shaders/layer_fragment.glsl");

/// The montage's atlas (`montage.rs`).
const MONTAGE_UNIT: u32 = 9;
/// Rows of the montage's atlas uploaded a frame: a 1080-row atlas goes up
/// over eight frames, about 1.4 MB each.
const MONTAGE_STRIP_ROWS: u32 = 136;
/// The scene whose relief is drawn as a mesh, before its backdrop.
const DIORAMA: usize = scene_index("Diorama");

/// The scenes' height at full size; the screen's own if it is smaller.
const BASE_HEIGHT: u32 = 720;
/// The glow is this many times smaller than the scenes, each way.
const BLOOM_DIVISOR: i32 = 8;
/// The shatter's shards (`shards.glsl`) are worked out at this many
/// times smaller than the picture, each way, once a change.
const SHARDS_DIVISOR: i32 = 2;
/// The unit `final` reads the shards from (the moments' units are 4 to 7).
const SHARDS_UNIT: u32 = 5;
/// Frames a scene must show alone before its frames are counted: the
/// first ones after a change of scene still carry the change's cost.
const STEADY_AFTER: u32 = 3;
/// Texture units the scenes may use, all saved and put back: the eight
/// every scene reads, and those of the scenes' own inputs and state
/// (`uDepth` on 8, `uMontage` on 9, `particles::STATE_UNIT` and
/// `STATE2_UNIT`).
const UNITS: usize = 13;
/// The unit the film's external texture binds to (`film.glsl`): past the
/// scenes' units, and only its external target is touched, saved and put
/// back by `film_frame` itself (querying that binding needs the extension).
const FILM_UNIT: u32 = UNITS as u32;
/// `GL_TEXTURE_EXTERNAL_OES` and its binding, for the film.
const TEXTURE_EXTERNAL: u32 = 0x8D65;
const TEXTURE_BINDING_EXTERNAL: u32 = 0x8D67;
/// The extension the film's shader needs.
const FILM_EXTENSION: &str = "GL_OES_EGL_image_external_essl3";

pub(super) type Gl = glow::Context;

/// A program and its uniforms by name.
pub(super) struct Program {
    pub(super) program: glow::Program,
    uniforms: HashMap<String, glow::UniformLocation>,
}

/// How the renderer draws: for the TV, live, or for a film rendered ahead
/// on a desktop GPU, as long as each frame takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quality {
    /// Scenes sized to keep the TV's frames on time (`sizing.rs`), at most
    /// `BASE_HEIGHT` tall; mediump pixels.
    #[default]
    Live,
    /// Every shader gets `#define FILM 1` (right after `#version`), and
    /// highp pixels (`fragment.glsl`), so a scene can do more under
    /// `#ifdef FILM`; scenes are drawn at the screen's full size, never
    /// shrunk; layers draw their `film_vertices`.
    Film,
}

impl Quality {
    /// `source` (a whole shader, starting `#version 300 es`) for this tier.
    fn define(self, source: &str) -> String {
        match (self, source.strip_prefix("#version 300 es\n")) {
            (Self::Film, Some(rest)) => format!("#version 300 es\n#define FILM 1\n{rest}"),
            _ => source.to_owned(),
        }
    }
}

/// A scene's programs: its full-screen pass (none for a scene of layers
/// alone, `SceneSpec::shader`) and each of its layers', in order.
struct ScenePrograms {
    main: Option<Program>,
    layers: Vec<Program>,
}

/// A texture to draw into.
pub(super) struct Target {
    pub(super) texture: glow::Texture,
    pub(super) framebuffer: glow::Framebuffer,
    pub(super) width: i32,
    pub(super) height: i32,
}

/// A scene's pair of textures: it reads one and draws into the other.
struct Slot {
    scene: Option<usize>,
    seed: f32,
    targets: [Target; 2],
    /// False until the scene has drawn into it since it was cleared.
    drawn: bool,
    /// True from when the scene comes on (gets this slot) until its first
    /// frame: a scene that simulates starts its simulation over then, and
    /// not when its size changes or while it is frozen, leaving.
    fresh: bool,
}

/// How much of each shade the app's words need shows, 0 to 1: see
/// `helpers.glsl`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Shade {
    /// The shallow strip along the top bar.
    pub top: f32,
    /// The shallow band along the bottom for cinema subtitles.
    pub subtitles: f32,
    /// The centered box for full lyrics.
    pub full_lyrics: f32,
}

/// How a frame shows the film (`Renderer::film_frame`).
#[derive(Debug, Clone, Copy)]
pub(super) struct FilmLook {
    pub(super) picture: Picture,
    /// How much it covers the scenes, 0 to 1.
    pub(super) mix: f32,
    /// The visuals' own fade in, as `uKeep` is for the scenes.
    pub(super) fade: f32,
    pub(super) shade: Shade,
    /// The screen's size.
    pub(super) width: u32,
    pub(super) height: u32,
}

/// How the renderer draws while the bench runs (`bench.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BenchDraw {
    /// Every scene's size, as a share of the full size.
    pub(super) size: f32,
    /// Whether scenes move; if not, each is drawn once and held, and only
    /// the shared passes run each frame.
    pub(super) scenes: bool,
}

/// What happened when the renderer started, for the server's log.
pub struct Report {
    pub renderer: String,
    pub version: String,
    pub errors: Vec<String>,
}

pub struct Renderer {
    quality: Quality,
    vao: glow::VertexArray,
    /// Each scene's programs, in the order of `SCENES`; none for a scene
    /// any of whose shaders failed to compile.
    scenes: Vec<Option<ScenePrograms>>,
    bright: Program,
    blur: Program,
    final_pass: Program,
    /// `final` for each change of scene, by its code (`transition.rs`);
    /// none for code 0, which is `final_pass`.
    changes: [Option<Program>; TRANSITIONS],
    /// The shatter's shards (`shards.glsl`): the program, the texture they
    /// are drawn into, and the change's seed and the picture's size they
    /// were drawn for.
    shards: Option<Program>,
    shard_field: Target,
    shards_drawn: Option<(u32, i32, i32)>,
    /// The framebuffer a datamosh's `final` draws into: the picture, and
    /// the frozen frame dragged a step on (`final.glsl`, `moshOut`).
    /// Which buffers it draws is its own state, not Skia's.
    mosh: glow::Framebuffer,
    present: Program,
    /// The song's film in place of the scenes (`film.glsl`, `film.rs`),
    /// when the GPU can sample the video decoder's pictures.
    film: Option<Program>,
    slots: [Slot; 2],
    /// The finished picture, the scenes' size, before `present` stretches it.
    picture: Target,
    /// False until `final` has drawn into the picture since it was resized.
    picture_drawn: bool,
    /// The glow, which `final` reads, then the bright parts it is blurred
    /// from, an eighth of the picture's size.
    bloom: [Target; 2],
    spectrum: glow::Texture,
    history: glow::Texture,
    wave: glow::Texture,
    noise: glow::Texture,
    fbm: glow::Texture,
    /// The song's score around now (`Listener::ahead`).
    score: glow::Texture,
    cover: glow::Texture,
    /// The cover uploaded, held so its identity can't be reused.
    cover_shown: Option<Arc<Cover>>,
    /// Diorama: its relief (`diorama.vert`), the cover's depth and the
    /// depth uploaded, its depth buffer and that buffer's size, and the
    /// shatter on a drop.
    relief: Option<Program>,
    depth: glow::Texture,
    depth_shown: Option<Arc<Depth>>,
    depth_buffer: Option<(glow::Renderbuffer, i32, i32)>,
    shatter: Shatter,
    /// The cover's palette (look.rs), painted each frame by the music.
    colors: Palette,
    has_cover: bool,
    /// Each scene's size, in the order of `SCENES`.
    sizing: [Sizing; SCENES.len()],
    /// Frames drawn, for taking turns.
    frame: u64,
    /// The scene the last frame drew alone, and how many frames in a row.
    alone: Option<usize>,
    steady: u32,
    /// The scenes that simulate before they draw (`sims.rs`).
    sims: Sims,
    /// The song's montage atlas (`uMontage`), the one uploaded, and which
    /// of its pictures shows this frame.
    montage: glow::Texture,
    montage_shown: Option<Arc<MontageAtlas>>,
    /// False until a montage that fits this GPU is uploaded, all of it.
    montage_fits: bool,
    /// The rows of `montage_shown` uploaded so far: it goes up a strip a
    /// frame (`MONTAGE_STRIP_ROWS`), not all at once.
    montage_rows: u32,
    cutter: Cutter,
    montage_shot: MontageShot,
    /// Set while the bench runs: sizes fixed, the sizing left alone.
    bench: Option<BenchDraw>,
    /// False from `discard_screen` until something covers the screen.
    covered: bool,
}

impl Renderer {
    /// Compile everything for the TV (`Quality::Live`). A scene that fails
    /// to compile is left out; the passes every frame needs must compile or
    /// there are no visuals.
    pub fn new(gl: &Gl) -> Result<(Self, Report), Report> {
        Self::new_with(gl, Quality::Live)
    }

    /// Compile everything for `quality`: see `Quality`.
    pub fn new_with(gl: &Gl, quality: Quality) -> Result<(Self, Report), Report> {
        let report = |errors| Report {
            renderer: unsafe { gl.get_parameter_string(glow::RENDERER) },
            version: unsafe { gl.get_parameter_string(glow::VERSION) },
            errors,
        };
        let mut errors = Vec::new();
        if gl.version().major < 3 {
            errors.push("OpenGL ES 3 is needed".to_owned());
            return Err(report(errors));
        }
        let saved = Saved::save(gl);
        let built = unsafe { Self::build(gl, quality, &mut errors) };
        saved.restore(gl);
        match built {
            Some(renderer) => Ok((renderer, report(errors))),
            None => Err(report(errors)),
        }
    }

    unsafe fn build(gl: &Gl, quality: Quality, errors: &mut Vec<String>) -> Option<Self> {
        unsafe {
            let fragment = |body: &str| {
                format!("#version 300 es\n{COMMON}\n{FRAGMENT}\n{HELPERS}\n#line 1\n{body}")
            };
            let vertex = format!("#version 300 es\n{FULLSCREEN}");
            // Every program goes through here, so a film's `FILM` reaches
            // them all, the simulations' too.
            let mut compile = |name: &str, vertex: &str, fragment: &str| {
                let (vertex, fragment) = (quality.define(vertex), quality.define(fragment));
                program(gl, &vertex, &fragment)
                    .map_err(|error| errors.push(format!("{name}: {error}")))
                    .ok()
            };
            // Each scene: its full-screen pass and its layers, all or none.
            let scenes = SCENES
                .iter()
                .map(|spec| {
                    let main = match &spec.shader {
                        Some(shader) => {
                            Some(compile(shader.file, &vertex, &fragment(shader.source))?)
                        }
                        None => None,
                    };
                    let mut layers = Vec::new();
                    for layer in spec.layers {
                        let (vertex, fragment) = layer_sources(spec, layer);
                        let name = format!(
                            "{} layer ({} + {})",
                            spec.name, layer.vertex.file, layer.fragment.file
                        );
                        match compile(&name, &vertex, &fragment) {
                            Some(program) => layers.push(program),
                            None => {
                                for program in main.iter().chain(&layers) {
                                    gl.delete_program(program.program);
                                }
                                return None;
                            }
                        }
                    }
                    Some(ScenePrograms { main, layers })
                })
                .collect();
            let diorama = SCENES[DIORAMA].shader.map_or("", |shader| shader.source);
            let relief_vertex = format!(
                "#version 300 es\n#define DIORAMA_MESH\n{COMMON}\n{HELPERS}\n#line 1\n{diorama}\n#line 1\n{}",
                include_str!("shaders/diorama.vert")
            );
            let relief = compile(
                "diorama.vert",
                &relief_vertex,
                &fragment(include_str!("shaders/diorama.frag")),
            );
            let bright = compile(
                "bright.glsl",
                &vertex,
                &fragment(include_str!("shaders/bright.glsl")),
            );
            let blur = compile(
                "blur.glsl",
                &vertex,
                &fragment(include_str!("shaders/blur.glsl")),
            );
            let final_pass = compile(
                "final.glsl",
                &vertex,
                &fragment(include_str!("shaders/final.glsl")),
            );
            // Each change of scene is `final.glsl` with its own code in
            // (`transition.rs`). One that fails to compile cuts instead.
            let changes = std::array::from_fn(|code| {
                (code > 0)
                    .then(|| {
                        compile(
                            &format!("final.glsl (change {code})"),
                            &vertex,
                            &fragment(&format!(
                                "#define TRANSITION {code}\n#line 1\n{}",
                                include_str!("shaders/final.glsl")
                            )),
                        )
                    })
                    .flatten()
            });
            let present = compile(
                "present.glsl",
                &vertex,
                &fragment(include_str!("shaders/present.glsl")),
            );
            // The song's film (`film.rs`) samples the video decoder's
            // pictures as an external texture, which needs an extension in
            // the shader. Only the TV plays films.
            let film = (quality == Quality::Live
                && gl.supported_extensions().contains(FILM_EXTENSION))
            .then(|| {
                compile(
                    "film.glsl",
                    &vertex,
                    &format!(
                        "#version 300 es\n#extension {FILM_EXTENSION} : require\n\
                         precision mediump samplerExternalOES;\n\
                         #define FILM_SAMPLER samplerExternalOES\n\
                         {COMMON}\n{FRAGMENT}\n{HELPERS}\n#line 1\n{}",
                        include_str!("shaders/film.glsl")
                    ),
                )
            })
            .flatten();
            // The shatter reads its shards from a texture this works out;
            // without it, a shatter cuts.
            let shards = compile(
                "shards.glsl",
                &vertex,
                &fragment(include_str!("shaders/shards.glsl")),
            );
            let mut changes = changes;
            if shards.is_none() {
                changes[1] = None;
            }
            let (Some(bright), Some(blur), Some(final_pass), Some(present)) =
                (bright, blur, final_pass, present)
            else {
                return None;
            };
            let mut sim_errors = Vec::new();
            let sims = Sims::new(gl, &mut compile, &fragment, &mut sim_errors);
            errors.extend(sim_errors);

            let vao = gl.create_vertex_array().ok()?;
            let spectrum = data_texture(gl, BANDS as i32, 1, glow::R8, false)?;
            let history = data_texture(gl, BANDS as i32, HISTORY_ROWS as i32, glow::R8, false)?;
            let wave = data_texture(gl, WAVE as i32, 1, glow::R8, false)?;
            let noise = data_texture(gl, 256, 256, glow::RGBA8, true)?;
            upload(gl, noise, 256, 256, glow::RGBA, &noise_pixels());
            let side = FBM_SIDE as i32;
            let fbm = data_texture(gl, side, side, glow::RGBA8, true)?;
            upload(gl, fbm, side, side, glow::RGBA, &fbm_pixels());
            let cover = data_texture(gl, COVER_SIDE as i32, COVER_SIDE as i32, glow::RGBA8, false)?;
            let score = data_texture(gl, SCORE_COLUMNS as i32, AHEAD_ROWS as i32, glow::R8, false)?;
            let depth = data_texture(gl, COVER_SIDE as i32, COVER_SIDE as i32, glow::R8, false)?;
            // Diorama's points read it smoothed, a few levels down.
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR_MIPMAP_LINEAR as i32,
            );
            gl.generate_mipmap(glow::TEXTURE_2D);
            let montage = data_texture(gl, 1, 1, glow::R8, false)?;
            let (width, height) = (16, 16);
            let slot = || -> Option<Slot> {
                Some(Slot {
                    scene: None,
                    seed: 0.0,
                    targets: [target(gl, width, height)?, target(gl, width, height)?],
                    drawn: false,
                    fresh: false,
                })
            };
            let slots = [slot()?, slot()?];
            let bloom = [target(gl, 4, 4)?, target(gl, 4, 4)?];
            let picture = target(gl, width, height)?;
            let shard_field = target(gl, 4, 4)?;
            let mosh = gl.create_framebuffer().ok()?;
            Some(Self {
                quality,
                vao,
                scenes,
                bright,
                blur,
                present,
                film,
                slots,
                final_pass,
                changes,
                shards,
                shard_field,
                shards_drawn: None,
                mosh,
                picture,
                picture_drawn: false,
                bloom,
                spectrum,
                history,
                wave,
                noise,
                fbm,
                score,
                cover,
                cover_shown: None,
                relief,
                depth,
                depth_shown: None,
                depth_buffer: None,
                shatter: Shatter::default(),
                colors: Palette::joshify(),
                has_cover: false,
                // (`Default` for arrays stops at 32 scenes.)
                sizing: std::array::from_fn(|_| Sizing::default()),
                frame: 0,
                alone: None,
                steady: 0,
                sims,
                montage,
                montage_shown: None,
                montage_fits: false,
                montage_rows: 0,
                cutter: Cutter::new(),
                montage_shot: MontageShot::default(),
                bench: None,
                covered: true,
            })
        }
    }

    /// Whether `scene` compiled (its full-screen pass and every layer), and
    /// has what it needs: a simulation's textures, for Diorama the cover
    /// and its depth, and for Montage the song's montage.
    pub fn can_draw(&self, scene: usize) -> bool {
        ready(
            scene,
            self.scenes.get(scene).is_some_and(Option::is_some),
            self.relief.is_some(),
            self.has_cover && self.depth_shown.is_some(),
        ) && self.sims.ready(scene)
            && (scene != MONTAGE || self.montage_fits)
    }

    /// Whether a slot holds a frame `scene` drew, which a change of scene
    /// can show frozen even when the scene can't draw any more.
    pub fn holds_frame(&self, scene: usize) -> bool {
        self.slots
            .iter()
            .any(|slot| slot.scene == Some(scene) && slot.drawn)
    }

    /// Show `atlas` (the song playing's montage) from now on, or none.
    /// Called every frame: a new atlas is uploaded a strip a frame, and
    /// Montage can draw once all of it is up.
    pub fn set_montage(&mut self, gl: &Gl, atlas: Option<&Arc<MontageAtlas>>) {
        let same = match (atlas, &self.montage_shown) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        let done = self
            .montage_shown
            .as_ref()
            .is_none_or(|shown| self.montage_rows >= shown.height);
        if same && done {
            return;
        }
        let saved = Saved::save(gl);
        unsafe {
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.montage));
            if !same {
                let largest = gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE);
                let fits = atlas.filter(|atlas| {
                    atlas.width as i32 <= largest && atlas.height as i32 <= largest
                });
                // Room for the new one (or a pixel, so the memory goes), its
                // rows to come.
                let (width, height) =
                    fits.map_or((1, 1), |atlas| (atlas.width as i32, atlas.height as i32));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                self.montage_shown = atlas.cloned();
                self.montage_fits = false;
                // One too large for this GPU never shows: none of it to upload.
                self.montage_rows = match (atlas, fits) {
                    (Some(atlas), None) => atlas.height,
                    _ => 0,
                };
            }
            // The next strip: a whole atlas in one call held up the frame it
            // came in (2560 × 1080 × 4 bytes on the UI thread).
            if let Some(atlas) = &self.montage_shown
                && self.montage_rows < atlas.height
            {
                let from = self.montage_rows;
                let rows = MONTAGE_STRIP_ROWS.min(atlas.height - from);
                let row_bytes = atlas.width as usize * 4;
                let bytes =
                    &atlas.rgba[from as usize * row_bytes..(from + rows) as usize * row_bytes];
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    from as i32,
                    atlas.width as i32,
                    rows as i32,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(bytes)),
                );
                self.montage_rows = from + rows;
                self.montage_fits = self.montage_rows >= atlas.height;
            }
        }
        saved.restore(gl);
    }

    /// Draw for the bench from now on (fixed sizes, scenes held or not), or
    /// as before (`None`).
    pub(super) fn set_bench(&mut self, bench: Option<BenchDraw>) {
        self.bench = bench;
    }

    /// First thing in a frame that will cover the whole screen (the
    /// scenes' picture or the film, opaque): tell a tiled GPU like the TV's
    /// Mali that the color the screen holds so far (Skia's clear) is not
    /// needed. Otherwise the first pass elsewhere (a
    /// scene's, the glow's), or the flush the film's texture update makes
    /// (`SurfaceTexture.updateTexImage`), ends the screen's pass with only
    /// that clear in it, and the GPU writes the whole screen out to memory
    /// for nothing: 8 MB at 1080p every frame.
    /// Call `cover_screen` once the frame is drawn.
    pub(super) fn discard_screen(&mut self, gl: &Gl) {
        self.covered = false;
        unsafe {
            // Only the color: Skia keeps its clips in the stencil, and
            // trusts what it left there for the UI it draws after us.
            let attachments = if gl
                .get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING)
                .is_none()
            {
                [glow::COLOR]
            } else {
                [glow::COLOR_ATTACHMENT0]
            };
            gl.invalidate_framebuffer(glow::FRAMEBUFFER, &attachments);
        }
    }

    /// After `discard_screen` and the frame's passes: if nothing covered
    /// the screen, clear it, so it never shows what its memory held.
    pub(super) fn cover_screen(&mut self, gl: &Gl) {
        if self.covered {
            return;
        }
        self.covered = true;
        let saved = Saved::save(gl);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, saved.framebuffer);
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
        saved.restore(gl);
    }

    /// The bench's floor: the screen pass alone, over whatever picture
    /// there is, after (if `split`) one tiny pass into a texture, as every
    /// live frame has before the screen.
    pub(super) fn bench_present(&mut self, gl: &Gl, (width, height): (u32, u32), split: bool) {
        if width == 0 || height == 0 {
            return;
        }
        let saved = Saved::save(gl);
        unsafe {
            self.set_pass_state(gl);
            if split {
                let tiny = &self.bloom[1];
                bind_target(gl, tiny);
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            self.present(gl, saved.framebuffer, (width, height));
        }
        saved.restore(gl);
    }

    /// The state every pass of ours starts from.
    unsafe fn set_pass_state(&self, gl: &Gl) {
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            gl.disable(glow::BLEND);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::DITHER);
            gl.color_mask(true, true, true, true);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            for unit in 0..UNITS as u32 {
                gl.bind_sampler(unit, None);
            }
        }
    }

    /// The screen: the picture stretched over it, with a fine grain.
    unsafe fn present(
        &mut self,
        gl: &Gl,
        screen: Option<glow::Framebuffer>,
        (width, height): (u32, u32),
    ) {
        unsafe {
            // Skia cleared it and has moved on to our passes, so a tiled GPU
            // would load it back from memory before this draw: clearing it
            // again says the picture covers it all. Its depth and stencil
            // too, if the surface has them: cleared colour alone, a Mali
            // still reads those back in, a whole screen's worth. Skia
            // doesn't keep anything in them across its flush before our
            // call, so it loses nothing.
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            gl.viewport(0, 0, width as i32, height as i32);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.stencil_mask(!0);
            gl.clear_stencil(0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
            gl.use_program(Some(self.present.program));
            bind_texture(gl, &self.present, "uPicture", 0, self.picture.texture);
            fullscreen(gl);
        }
        self.covered = true;
    }

    /// Each scene shown so far and its size, for the server's log, with
    /// how its frames came alone since the last report (and starts that
    /// count over): "Silk 100% (60 fps), Halo 60% (52 fps, 4% late),
    /// Terrain 35% at 30 fps".
    pub fn sizes(&mut self) -> String {
        let sizes: Vec<String> = self
            .sizing
            .iter_mut()
            .zip(SCENES.iter())
            .filter(|(sizing, _)| sizing.shown())
            .map(|(sizing, spec)| {
                let rate = if sizing.half_rate() { " at 30 fps" } else { "" };
                let seen = sizing.take_seen();
                format!(
                    "{} {:.0}%{rate}{}",
                    spec.name,
                    sizing.scale() * 100.0,
                    seen_line(seen)
                )
            })
            .collect();
        if sizes.is_empty() {
            "none shown yet".to_owned()
        } else {
            sizes.join(", ")
        }
    }

    /// Show `cover` (or none) from now on.
    pub fn set_cover(&mut self, gl: &Gl, cover: Option<&Arc<Cover>>) {
        let same = match (cover, &self.cover_shown) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.cover_shown = cover.cloned();
        self.has_cover = cover.is_some();
        self.colors = cover.map_or_else(Palette::joshify, |cover| cover.palette);
        if let Some(cover) = cover {
            let saved = Saved::save(gl);
            unsafe {
                upload(
                    gl,
                    self.cover,
                    COVER_SIDE as i32,
                    COVER_SIDE as i32,
                    glow::RGBA,
                    &cover.rgba,
                );
            }
            saved.restore(gl);
        }
    }

    /// Raise the cover by `depth` (or none: Diorama can't show) from now on.
    /// The engine gives the depth of the cover it shows, or none.
    pub fn set_depth(&mut self, gl: &Gl, depth: Option<&Arc<Depth>>) {
        let same = match (depth, &self.depth_shown) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.depth_shown = depth.cloned();
        if let Some(depth) = depth {
            let saved = Saved::save(gl);
            unsafe {
                upload(
                    gl,
                    self.depth,
                    COVER_SIDE as i32,
                    COVER_SIDE as i32,
                    glow::RED,
                    &depth.pixels,
                );
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            saved.restore(gl);
        }
    }

    /// The last frame took `dt` seconds, on a screen refreshing every
    /// `period`: keep the size of the scene it drew in step. Only frames
    /// that drew one scene alone, a few in a row, count, so a change of
    /// scene never sizes either one. True when a scene's size changed.
    pub fn pace(&mut self, dt: f32, period: f32) -> bool {
        let Some(scene) = self.alone else {
            return false;
        };
        // A film takes as long as it takes: always the full size.
        if self.quality == Quality::Film {
            return false;
        }
        if self.steady < STEADY_AFTER {
            return false;
        }
        let sizing = &mut self.sizing[scene];
        let name = SCENES[scene].name;
        let change = sizing.frame(dt, period);
        match change {
            Some(Change::Shrank) if sizing.half_rate() => {
                log::info!("visuals: {name} frames are slow, drawing it at 30 fps");
            }
            Some(Change::Shrank) => {
                log::info!(
                    "visuals: {name} frames are slow, drawing it at {}",
                    sizing.scale()
                );
            }
            Some(Change::Grew) => {
                log::info!(
                    "visuals: {name} has room to grow, drawing it at {}",
                    sizing.scale()
                );
            }
            Some(Change::Back) => {
                log::info!(
                    "visuals: {name} was no quicker smaller, drawing it at {} again",
                    sizing.scale()
                );
            }
            None => {}
        }
        change.is_some()
    }

    /// Each scene's size, to start from next time (`sizing::remember`).
    pub fn remembered_sizes(&self) -> String {
        sizing::remember(SCENES.iter().map(|spec| spec.name).zip(self.sizing.iter()))
    }

    /// Start each scene at the size `remembered_sizes` kept for it.
    pub fn resume_sizes(&mut self, text: &str) {
        for (sizing, spec) in self.sizing.iter_mut().zip(SCENES.iter()) {
            if let Some(step) = sizing::remembered(text, spec.name) {
                sizing.resume(step);
            }
        }
    }

    /// Draw one frame onto the screen, `width` × `height` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gl: &Gl,
        music: &Music,
        listener: &mut Listener,
        shot: &Shot,
        fade: f32,
        shade: Shade,
        (width, height): (u32, u32),
    ) {
        if width == 0 || height == 0 {
            return;
        }
        self.frame = self.frame.wrapping_add(1);
        // Diorama shatters itself only on a drop that lands while it shows
        // alone; a drop it comes in on, the change shatters (`Shatter`).
        self.shatter
            .hear(music, shot.current.scene == DIORAMA && shot.next.is_none());
        let saved = Saved::save(gl);
        unsafe {
            self.set_pass_state(gl);

            // The montage's cut, once a frame, while it may show.
            if self.montage_fits
                && let Some(atlas) = &self.montage_shown
                && (shot.current.scene == MONTAGE
                    || shot.next.is_some_and(|(next, _)| next.scene == MONTAGE))
            {
                self.montage_shot = self.cutter.update(music, atlas);
            }

            upload(
                gl,
                self.spectrum,
                BANDS as i32,
                1,
                glow::RED,
                &listener.spectrum,
            );
            upload(gl, self.wave, WAVE as i32, 1, glow::RED, &listener.wave);
            if listener.take_ahead_changed() {
                upload(
                    gl,
                    self.score,
                    SCORE_COLUMNS as i32,
                    AHEAD_ROWS as i32,
                    glow::RED,
                    &listener.ahead,
                );
            }
            if listener.take_history_changed() {
                upload(
                    gl,
                    self.history,
                    BANDS as i32,
                    HISTORY_ROWS as i32,
                    glow::RED,
                    &listener.history,
                );
            }

            let screen = (width, height);
            let next = shot.next.map(|(next, _)| next.scene);
            // While another scene takes over, the one leaving is frozen:
            // its slot keeps its last frame, at its size, untouched.
            let a = self.ensure_slot(gl, shot.current, next, screen, next.is_some());
            let b = shot.next.map(|(next, _)| {
                self.ensure_slot(gl, next, Some(shot.current.scene), screen, false)
            });
            let mix = shot.next.map_or(0.0, |(_, progress)| progress);
            let look = Screen::new(music, self.colors.paint(&Mood::of(music)).anchor());

            // Which scenes move this frame.
            let even = self.frame.is_multiple_of(2);
            let (draw_a, draw_b) = match b {
                // During a change of scene only the one coming in draws, at
                // full rate; the one leaving holds its last frame, which
                // `final` destroys. (One never drawn draws once.)
                Some(b) => (!self.slots[a].drawn, !look.hold || !self.slots[b].drawn),
                // A scene too heavy for this TV even at its smallest moves
                // every other frame; the screen still shows every frame.
                // A held frame (a stutter, a stop) repeats. The bench may
                // hold the scene to time the rest.
                None => {
                    let half_rate =
                        self.bench.is_none() && self.sizing[shot.current.scene].half_rate();
                    let moving = self.bench.is_none_or(|bench| bench.scenes);
                    (
                        (!half_rate || even || !self.picture_drawn) && !look.hold && moving
                            || !self.slots[a].drawn,
                        false,
                    )
                }
            };
            let alone = (b.is_none() && !look.hold).then_some(shot.current.scene);
            self.steady = if alone.is_some() && alone == self.alone {
                self.steady.saturating_add(1)
            } else {
                0
            };
            self.alone = alone;

            if draw_a {
                self.draw_scene(gl, a, shot.current, music, listener);
            }
            if draw_b && let (Some(b), Some((next, _))) = (b, shot.next) {
                self.draw_scene(gl, b, next, music, listener);
            }
            // The camera moves every frame a change runs or a frame is held;
            // otherwise only when a scene drew (and every frame of the
            // bench, which times it).
            if draw_a || draw_b || b.is_some() || look.hold || self.bench.is_some() {
                let change = SceneChange {
                    kind: shot.kind,
                    progress: mix,
                    seed: shot.next.map_or(0.0, |(next, _)| next.seed),
                };
                self.compose(
                    gl,
                    a,
                    b,
                    shot.current,
                    change,
                    &look,
                    fade,
                    shade,
                    music,
                    listener,
                );
            }

            self.present(gl, saved.framebuffer, (width, height));
        }
        saved.restore(gl);
    }

    /// Whether this GPU can show a song's film.
    pub fn can_draw_film(&self) -> bool {
        self.film.is_some()
    }

    /// The film's first part of a frame, before the scenes: take the
    /// `current` player's newest frame into its texture (every frame, or
    /// its decoder stalls with nowhere to put the next). Returns the frame
    /// the texture holds, once it holds one. First, since the texture's
    /// update flushes the GL commands so far (`updateTexImage`): before
    /// anything is drawn on the screen, that ends a pass that holds nothing
    /// worth keeping (`discard_screen`); after, it would end the screen's
    /// pass midway, and the film drawn over the scenes would read the
    /// whole screen back in.
    pub(super) fn film_latch(&mut self, gl: &Gl, current: Option<&mut Player>) -> Option<usize> {
        let (Some(_), Some(current)) = (&self.film, current) else {
            return None;
        };
        let saved = Saved::save(gl);
        let latched = unsafe {
            gl.active_texture(glow::TEXTURE0 + FILM_UNIT);
            let bound = gl.get_parameter_texture(TEXTURE_BINDING_EXTERNAL);
            // Taking the newest frame binds its texture to this unit's
            // external target.
            let latched = current.latch();
            gl.active_texture(glow::TEXTURE0 + FILM_UNIT);
            gl.bind_texture(TEXTURE_EXTERNAL, bound);
            latched
        };
        saved.restore(gl);
        latched
    }

    /// The film's last part of a frame, after the scenes (if they drew):
    /// draw a film picture over the whole screen (`film.glsl`), over the
    /// scenes at `look.mix`, or alone.
    pub(super) fn film_frame(
        &mut self,
        gl: &Gl,
        current: Option<&Player>,
        leaving: Option<&Player>,
        look: Option<FilmLook>,
    ) {
        let Some(film) = &self.film else {
            return;
        };
        let Some(look) = look else {
            return;
        };
        let saved = Saved::save(gl);
        unsafe {
            gl.active_texture(glow::TEXTURE0 + FILM_UNIT);
            let bound = gl.get_parameter_texture(TEXTURE_BINDING_EXTERNAL);
            let sampler = gl.get_parameter_sampler(glow::SAMPLER_BINDING);
            gl.bind_sampler(FILM_UNIT, None);
            let picture = Some(look).and_then(|look| {
                let player = match look.picture {
                    Picture::Current => current,
                    Picture::Leaving => leaving,
                }?;
                Some((look, player.texture(), player.transform()?))
            });
            if let Some((look, texture, transform)) = picture
                && look.width > 0
                && look.height > 0
            {
                let (width, height) = (look.width as i32, look.height as i32);
                gl.bind_vertex_array(Some(self.vao));
                gl.disable(glow::SCISSOR_TEST);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::STENCIL_TEST);
                gl.disable(glow::CULL_FACE);
                gl.disable(glow::DITHER);
                gl.color_mask(true, true, true, true);
                gl.bind_framebuffer(glow::FRAMEBUFFER, saved.framebuffer);
                gl.viewport(0, 0, width, height);
                if look.mix >= 1.0 {
                    // The film alone: the screen as `draw` leaves it for a
                    // tiled GPU, cleared so nothing is read back.
                    self.covered = true;
                    gl.disable(glow::BLEND);
                    gl.clear_color(0.0, 0.0, 0.0, 1.0);
                    gl.depth_mask(true);
                    gl.clear_depth_f32(1.0);
                    gl.stencil_mask(!0);
                    gl.clear_stencil(0);
                    gl.clear(
                        glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT,
                    );
                } else {
                    // Over the scenes, keeping the screen's alpha.
                    gl.enable(glow::BLEND);
                    gl.blend_equation(glow::FUNC_ADD);
                    gl.blend_func_separate(
                        glow::SRC_ALPHA,
                        glow::ONE_MINUS_SRC_ALPHA,
                        glow::ZERO,
                        glow::ONE,
                    );
                }
                gl.use_program(Some(film.program));
                gl.bind_texture(TEXTURE_EXTERNAL, Some(texture));
                if let Some(at) = film.uniforms.get("uFilm") {
                    gl.uniform_1_i32(Some(at), FILM_UNIT as i32);
                }
                if let Some(at) = film.uniforms.get("uFilmTransform") {
                    gl.uniform_matrix_4_f32_slice(Some(at), false, &transform);
                }
                set_vec2(gl, film, "uRes", width as f32, height as f32);
                set_f32(gl, film, "uMix", look.mix.clamp(0.0, 1.0));
                set_f32(gl, film, "uKeep", look.fade);
                set_f32(gl, film, "uTop", look.shade.top);
                set_f32(gl, film, "uSubtitles", look.shade.subtitles);
                set_f32(gl, film, "uFullLyrics", look.shade.full_lyrics);
                fullscreen(gl);
            }
            gl.active_texture(glow::TEXTURE0 + FILM_UNIT);
            gl.bind_texture(TEXTURE_EXTERNAL, bound);
            gl.bind_sampler(FILM_UNIT, sampler);
        }
        saved.restore(gl);
    }

    /// The glow, then the picture: the scenes in slots `a` and `b` (if
    /// any) put together at the larger one's size.
    #[allow(clippy::too_many_arguments)]
    unsafe fn compose(
        &mut self,
        gl: &Gl,
        a: usize,
        b: Option<usize>,
        current: Showing,
        change: SceneChange,
        look: &Screen,
        fade: f32,
        shade: Shade,
        music: &Music,
        listener: &Listener,
    ) {
        let mix = change.progress;
        unsafe {
            let out_a = &self.slots[a].targets[0];
            let out_b = &self.slots[b.unwrap_or(a)].targets[0];
            let wide = out_a.width.max(out_b.width);
            let tall = out_a.height.max(out_b.height);
            if (self.picture.width, self.picture.height) != (wide, tall) {
                resize(gl, &mut self.picture, wide, tall);
                let (glow_wide, glow_tall) =
                    ((wide / BLOOM_DIVISOR).max(1), (tall / BLOOM_DIVISOR).max(1));
                for target in &mut self.bloom {
                    resize(gl, target, glow_wide, glow_tall);
                }
                self.picture_drawn = false;
            }
            let out_a = &self.slots[a].targets[0];
            let out_b = &self.slots[b.unwrap_or(a)].targets[0];

            // The bright parts, into the second glow target...
            let [soft, bright] = &self.bloom;
            begin_pass(gl, bright);
            gl.use_program(Some(self.bright.program));
            self.set_music(
                gl,
                &self.bright,
                music,
                (bright.width, bright.height),
                None,
                listener,
            );
            bind_texture(gl, &self.bright, "uSceneA", 0, out_a.texture);
            bind_texture(gl, &self.bright, "uSceneB", 1, out_b.texture);
            set_f32(gl, &self.bright, "uMix", mix);
            set_vec2(
                gl,
                &self.bright,
                "uTexel",
                1.0 / out_a.width as f32,
                1.0 / out_a.height as f32,
            );
            fullscreen(gl);

            // ...blurred into the first...
            begin_pass(gl, soft);
            gl.use_program(Some(self.blur.program));
            bind_texture(gl, &self.blur, "uSource", 0, bright.texture);
            set_vec2(
                gl,
                &self.blur,
                "uTexel",
                1.0 / bright.width as f32,
                1.0 / bright.height as f32,
            );
            fullscreen(gl);

            // A shatter's shards, once a change, at half the picture's
            // size: which shard each place belongs to (`shards.glsl`).
            let shattering = b.is_some() && change.code() == 1;
            if shattering && let Some(shards) = &self.shards {
                let (wide, tall) = (
                    (wide / SHARDS_DIVISOR).max(1),
                    (tall / SHARDS_DIVISOR).max(1),
                );
                let drawn = Some((change.seed.to_bits(), wide, tall));
                if self.shards_drawn != drawn {
                    if (self.shard_field.width, self.shard_field.height) != (wide, tall) {
                        resize(gl, &mut self.shard_field, wide, tall);
                    }
                    begin_pass(gl, &self.shard_field);
                    gl.use_program(Some(shards.program));
                    set_vec2(gl, shards, "uRes", wide as f32, tall as f32);
                    set_f32(gl, shards, "uTransSeed", change.seed);
                    bind_texture(gl, shards, "uNoise", 0, self.noise);
                    fullscreen(gl);
                    self.shards_drawn = drawn;
                }
            }

            // A datamosh's `final` also drags the frozen frame (slot `a`)
            // a step on, into the other of its pair, the picture's size.
            let moshing = b.is_some() && change.code() == 4 && self.changes[4].is_some();
            if moshing {
                let (wide, tall) = (self.picture.width, self.picture.height);
                let spare = &mut self.slots[a].targets[1];
                if (spare.width, spare.height) != (wide, tall) {
                    resize(gl, spare, wide, tall);
                }
            }
            let out_a = &self.slots[a].targets[0];
            let out_b = &self.slots[b.unwrap_or(a)].targets[0];

            // ...and the picture, the scenes' size.
            let picture = &self.picture;
            // The change's own program, while one runs.
            let program = b
                .and_then(|_| self.changes[change.code()].as_ref())
                .unwrap_or(&self.final_pass);
            if moshing {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.mosh));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(picture.texture),
                    0,
                );
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT1,
                    glow::TEXTURE_2D,
                    Some(self.slots[a].targets[1].texture),
                    0,
                );
                let both = [glow::COLOR_ATTACHMENT0, glow::COLOR_ATTACHMENT1];
                gl.draw_buffers(&both);
                gl.viewport(0, 0, picture.width, picture.height);
                gl.invalidate_framebuffer(glow::FRAMEBUFFER, &both);
            } else {
                begin_pass(gl, picture);
            }
            gl.use_program(Some(program.program));
            self.set_music(
                gl,
                program,
                music,
                (picture.width, picture.height),
                Some(current),
                listener,
            );
            // `final` reads the scene showing first, then the frozen one
            // a change destroys.
            let (showing, frozen) = if b.is_some() {
                (out_b, out_a)
            } else {
                (out_a, out_b)
            };
            bind_texture(gl, program, "uSceneA", 0, showing.texture);
            bind_texture(gl, program, "uSceneB", 1, frozen.texture);
            bind_texture(gl, program, "uBloom", 2, soft.texture);
            bind_texture(gl, program, "uNoise", 3, self.noise);
            // The changes of scene read the fractal noise too, and the
            // shatter its shards.
            bind_texture(gl, program, "uFbm", 4, self.fbm);
            if shattering {
                bind_texture(
                    gl,
                    program,
                    "uShards",
                    SHARDS_UNIT,
                    self.shard_field.texture,
                );
            }
            set_f32(gl, program, "uMix", mix);
            set_f32(gl, program, "uTransStep", (music.dt * 60.0).clamp(0.0, 3.0));
            // The change of scene (`transition.rs`) and the moments
            // (`Screen`): the build and the inhale.
            set_f32(gl, program, "uTransSeed", change.seed);
            set_f32(gl, program, "uCueInhale", look.inhale);
            set_f32(gl, program, "uPunch", look.punch);
            set_f32(gl, program, "uBulge", look.bulge);
            set_f32(gl, program, "uLift", look.lift);
            set_f32(gl, program, "uSplit", look.split);
            set_f32(gl, program, "uGlow", look.glow);
            set_f32(gl, program, "uSat", look.saturation);
            set_vec3(gl, program, "uFlash", look.flash);
            set_vec3(gl, program, "uVignette", look.vignette);
            // The fade in; the words' shade is only where they are
            // (`final.glsl`).
            set_f32(gl, program, "uKeep", fade);
            set_f32(gl, program, "uTop", shade.top);
            set_f32(gl, program, "uSubtitles", shade.subtitles);
            set_f32(gl, program, "uFullLyrics", shade.full_lyrics);
            fullscreen(gl);
            self.picture_drawn = true;
            if moshing {
                self.slots[a].targets.swap(0, 1);
            }
        }
    }

    /// The size `scene` draws at on a `width` × `height` screen.
    fn scene_size(&self, scene: usize, (width, height): (u32, u32)) -> (i32, i32) {
        if self.quality == Quality::Film {
            return (width as i32, height as i32);
        }
        let scale = self
            .bench
            .map_or_else(|| self.sizing[scene].scale(), |bench| bench.size);
        let tall = (BASE_HEIGHT.min(height) as f32 * scale).round().max(90.0);
        let wide = (tall * width as f32 / height as f32).round();
        (wide as i32, tall as i32)
    }

    /// The slot holding `showing`, at its size, giving it one (cleared) if
    /// it has none, never the one holding `keep`. A `frozen` scene (one
    /// leaving, whose last frame a change destroys) keeps its slot as it
    /// is, whatever its size.
    unsafe fn ensure_slot(
        &mut self,
        gl: &Gl,
        showing: Showing,
        keep: Option<usize>,
        screen: (u32, u32),
        frozen: bool,
    ) -> usize {
        unsafe {
            let (wide, tall) = self.scene_size(showing.scene, screen);
            let held = self
                .slots
                .iter()
                .position(|slot| slot.scene == Some(showing.scene));
            if frozen && let Some(index) = held {
                return index;
            }
            let index = held.unwrap_or_else(|| {
                // Take a slot no scene on screen is using.
                self.slots
                    .iter()
                    .position(|slot| slot.scene.is_none())
                    .unwrap_or_else(|| usize::from(keep.is_some() && self.slots[0].scene == keep))
            });
            let slot = &mut self.slots[index];
            slot.seed = showing.seed;
            // Both of the pair: a datamosh leaves them different sizes.
            let sized = slot
                .targets
                .iter()
                .all(|target| target.width == wide && target.height == tall);
            if held.is_some() && sized {
                return index;
            }
            // A new scene, or a new size: it starts over from black, since
            // its first frame reads the one before.
            slot.scene = Some(showing.scene);
            slot.drawn = false;
            slot.fresh |= held.is_none();
            for target in &mut slot.targets {
                if !sized {
                    resize(gl, target, wide, tall);
                }
                bind_target(gl, target);
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            index
        }
    }

    /// Free the slots no shot uses, so the next scene to come gets a clean one.
    pub fn release_unused(&mut self, shot: &Shot) {
        let used = |scene: Option<usize>| {
            scene == Some(shot.current.scene)
                || shot.next.is_some_and(|(next, _)| scene == Some(next.scene))
        };
        for slot in &mut self.slots {
            if !used(slot.scene) {
                slot.scene = None;
            }
        }
    }

    unsafe fn draw_scene(
        &mut self,
        gl: &Gl,
        slot: usize,
        showing: Showing,
        music: &Music,
        listener: &Listener,
    ) {
        unsafe {
            let scene = showing.scene;
            if scene == DIORAMA {
                if self.slots[slot].fresh {
                    // Coming on, it starts whole.
                    self.shatter = Shatter::default();
                }
                let target = &self.slots[slot].targets[1];
                self.ensure_depth_buffer(gl, target.width, target.height);
                self.draw_diorama(gl, slot, showing, music, listener);
                let slot = &mut self.slots[slot];
                slot.targets.swap(0, 1);
                slot.drawn = true;
                slot.fresh = false;
                return;
            }
            // Layers that depth-test get the depth buffer, the target's size.
            let spec = &SCENES[scene];
            let depth = spec.layers.iter().any(|layer| layer.depth);
            if depth {
                let target = &self.slots[slot].targets[1];
                self.ensure_depth_buffer(gl, target.width, target.height);
            }
            let [read, write] = &self.slots[slot].targets;
            let fresh = self.slots[slot].fresh;
            // A scene that simulates runs its simulation first, from the
            // start on its first frame.
            let mut sims = std::mem::take(&mut self.sims);
            let size = (write.width, write.height);
            let prepare = |program: &Program| {
                self.set_music(gl, program, music, size, Some(showing), listener);
                self.bind_inputs(gl, program, None);
            };
            sims.before(gl, scene, music, showing.seed, fresh, &prepare);
            // The depth buffer goes on before the first draw, not between
            // the passes: a tiled GPU would write the picture out and read
            // it back in to change what the target has.
            let depth_buffer = self.depth_buffer.filter(|_| depth);
            begin_scene_pass(gl, write, depth_buffer.map(|(buffer, _, _)| buffer));
            let programs = self.scenes.get(scene).and_then(Option::as_ref);
            match programs.map(|programs| &programs.main) {
                Some(Some(program)) => {
                    gl.use_program(Some(program.program));
                    self.set_music(gl, program, music, size, Some(showing), listener);
                    self.bind_inputs(gl, program, Some(read.texture));
                    sims.bind(gl, scene, program);
                    fullscreen(gl);
                }
                // A scene of layers alone starts from black.
                Some(None) => {
                    gl.clear_color(0.0, 0.0, 0.0, 1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
                None => {}
            }
            sims.after(gl, scene, write, &prepare);
            if let Some(programs) = programs {
                for (layer, program) in spec.layers.iter().zip(&programs.layers) {
                    // A layer whose depth buffer couldn't be made is left out.
                    if layer.depth && depth_buffer.is_none() {
                        continue;
                    }
                    set_layer_state(gl, layer);
                    gl.use_program(Some(program.program));
                    self.set_music(gl, program, music, size, Some(showing), listener);
                    self.bind_inputs(gl, program, Some(read.texture));
                    let mode = layer.primitive.gl();
                    let vertices = layer.count(self.quality == Quality::Film);
                    // The vertex shader normalises `gl_VertexID` by these.
                    if let Some(at) = program.uniforms.get("uVertices") {
                        gl.uniform_1_i32(Some(at), vertices);
                    }
                    if let Some(at) = program.uniforms.get("uInstances") {
                        gl.uniform_1_i32(Some(at), layer.instances);
                    }
                    if layer.instances > 1 {
                        gl.draw_arrays_instanced(mode, 0, vertices, layer.instances);
                    } else {
                        gl.draw_arrays(mode, 0, vertices);
                    }
                }
                gl.disable(glow::BLEND);
                gl.disable(glow::DEPTH_TEST);
                gl.depth_mask(true);
            }
            if depth_buffer.is_some() {
                // The depth is not needed after the frame: don't write it out.
                gl.invalidate_framebuffer(glow::FRAMEBUFFER, &[glow::DEPTH_ATTACHMENT]);
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::DEPTH_ATTACHMENT,
                    glow::RENDERBUFFER,
                    None,
                );
            }
            self.sims = sims;
            let slot = &mut self.slots[slot];
            slot.targets.swap(0, 1);
            slot.drawn = true;
            slot.fresh = false;
        }
    }

    /// Diorama's depth buffer, `width` × `height`.
    unsafe fn ensure_depth_buffer(&mut self, gl: &Gl, width: i32, height: i32) {
        unsafe {
            if let Some((_, wide, tall)) = self.depth_buffer
                && (wide, tall) == (width, height)
            {
                return;
            }
            let buffer = match self.depth_buffer.take() {
                Some((buffer, _, _)) => buffer,
                None => match gl.create_renderbuffer() {
                    Ok(buffer) => buffer,
                    Err(_) => return,
                },
            };
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buffer));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT16, width, height);
            self.depth_buffer = Some((buffer, width, height));
        }
    }

    /// Diorama, into the slot's second target: the relief, with the depth
    /// buffer lent to the target for the frame, then (in a film always, on
    /// the TV only while it shatters) the backdrop behind it, only where it
    /// left the picture empty (drawn at the far plane, so the depth test
    /// throws away every pixel the relief covered before it is shaded).
    unsafe fn draw_diorama(
        &self,
        gl: &Gl,
        slot: usize,
        showing: Showing,
        music: &Music,
        listener: &Listener,
    ) {
        unsafe {
            let [read, write] = &self.slots[slot].targets;
            let backdrop = self
                .scenes
                .get(DIORAMA)
                .and_then(Option::as_ref)
                .and_then(|programs| programs.main.as_ref());
            let (Some(backdrop), Some(relief), Some((buffer, _, _))) =
                (backdrop, &self.relief, self.depth_buffer)
            else {
                begin_pass(gl, write);
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
                return;
            };
            bind_target(gl, write);
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(buffer),
            );
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            let size = (write.width, write.height);

            gl.use_program(Some(relief.program));
            self.set_music(gl, relief, music, size, Some(showing), listener);
            self.bind_inputs(gl, relief, None);
            let [exposure, mono] = self
                .cover_shown
                .as_ref()
                .map_or([1.0, 0.0], |cover| diorama::cover_tone(&cover.rgba));
            set_vec2(gl, relief, "uDioramaCover", exposure, mono);
            let shatter = self.shatter.now(music);
            let (mode, points) = diorama::relief_draw(shatter, self.quality == Quality::Film);
            gl.draw_arrays(mode, 0, points);

            // The backdrop, wherever the relief left the picture empty:
            // between the shards, and in a film past the panorama's far
            // ends too. The TV leaves those black (the backdrop is nearly
            // black there) and draws it only between the shards: a whole
            // screen's pass more, even one the depth test mostly throws
            // away, costs it more than the relief's own pixels.
            if shatter[1] > 0.0 || self.quality == Quality::Film {
                gl.depth_func(glow::LEQUAL);
                gl.depth_mask(false);
                gl.depth_range_f32(1.0, 1.0);
                gl.use_program(Some(backdrop.program));
                self.set_music(gl, backdrop, music, size, Some(showing), listener);
                self.bind_inputs(gl, backdrop, Some(read.texture));
                fullscreen(gl);
                gl.depth_range_f32(0.0, 1.0);
            }

            // The depth is not needed after the frame: don't write it out.
            gl.invalidate_framebuffer(glow::FRAMEBUFFER, &[glow::DEPTH_ATTACHMENT]);
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                None,
            );
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(true);
        }
    }

    unsafe fn bind_inputs(&self, gl: &Gl, program: &Program, prev: Option<glow::Texture>) {
        unsafe {
            bind_texture(gl, program, "uCover", 0, self.cover);
            bind_texture(gl, program, "uSpectrum", 1, self.spectrum);
            bind_texture(gl, program, "uHistory", 2, self.history);
            bind_texture(gl, program, "uWave", 3, self.wave);
            if let Some(prev) = prev {
                bind_texture(gl, program, "uPrev", 4, prev);
            }
            bind_texture(gl, program, "uNoise", 5, self.noise);
            bind_texture(gl, program, "uFbm", 6, self.fbm);
            bind_texture(gl, program, "uScore", 7, self.score);
            bind_texture(gl, program, "uDepth", 8, self.depth);
            if program.uniforms.contains_key("uMontage") {
                bind_texture(gl, program, "uMontage", MONTAGE_UNIT, self.montage);
                let shot = &self.montage_shot;
                for (name, [x, y, z, w]) in [
                    ("uMontageGrid", shot.grid),
                    ("uMontageA", shot.a),
                    ("uMontageB", shot.b),
                    ("uMontageCut", shot.cut),
                    ("uMontageMix", shot.mix),
                    ("uMontageTone", shot.tone),
                ] {
                    if let Some(at) = program.uniforms.get(name) {
                        gl.uniform_4_f32(Some(at), x, y, z, w);
                    }
                }
            }
        }
    }

    unsafe fn set_music(
        &self,
        gl: &Gl,
        program: &Program,
        music: &Music,
        (width, height): (i32, i32),
        showing: Option<Showing>,
        listener: &Listener,
    ) {
        unsafe {
            let f = |name: &str, value: f32| set_f32(gl, program, name, value);
            let seed = showing.map_or(0.0, |showing| showing.seed);
            set_vec2(gl, program, "uRes", width as f32, height as f32);
            f("uTime", music.time);
            f("uSceneTime", showing.map_or(0.0, |showing| showing.age));
            f("uDrive", music.drive);
            f("uBeats", music.beats);
            f("uBar", music.bar);
            f("uBeatPulse", music.beat_pulse);
            f("uBarPulse", music.bar_pulse);
            f("uKick", music.kick);
            f("uHit", hit(music));
            f("uAccent", music.accent);
            f("uEnergy", music.energy);
            f("uTension", music.tension);
            f("uDrop", music.drop);
            f("uIntensity", music.intensity);
            f("uSeed", seed);
            f("uHasCover", if self.has_cover { 1.0 } else { 0.0 });
            f("uHistoryAge", listener.history_age);
            if let Some(at) = program.uniforms.get("uBands") {
                let [bass, mid, treble, level] = music.bands;
                gl.uniform_4_f32(Some(at), bass, mid, treble, level);
            }
            if let Some(at) = program.uniforms.get("uLevels") {
                let levels: [f32; LEVELS] = music.levels;
                gl.uniform_1_f32_slice(Some(at), &levels);
            }
            let parts = &music.parts;
            f("uBeatSeconds", music.beat_seconds);
            f("uSnare", parts.snare);
            f("uHat", parts.hat);
            f("uDrums", parts.drums);
            f("uLead", parts.lead);
            f("uMelody", parts.melody);
            f("uBass", parts.bass);
            f("uBright", parts.brightness);
            f("uChordChange", parts.chord_change);
            f("uStop", parts.stop);
            f("uRiser", parts.riser);
            f("uFill", parts.fill);
            f("uRepeat", parts.repeat);
            f(
                "uSection",
                music
                    .section
                    .as_ref()
                    .map_or(0.0, |section| section.group as f32),
            );
            // The choreography (`cues.rs`): seconds until the build under
            // way lands, how far into it, and the climax.
            f("uCueIn", parts.cue.until);
            f("uCueBuild", parts.cue.build);
            f("uCueClimax", parts.cue.climax);
            f("uCueSince", parts.cue.since);
            f("uCueLanded", parts.cue.landed);
            f("uDt", music.dt.clamp(1.0 / 240.0, 0.1));
            f("uScoreRate", listener.ahead_rate);
            f("uScoreShift", listener.ahead_shift);
            f("uScoreBehind", AHEAD_BEHIND as f32);
            // The cover's palette as the music moves it (look.rs): the
            // harmony turns it, a minor chord cools it, a new chord lights
            // it, and the walk along it drifts.
            let painted = self.colors.paint(&Mood::of(music));
            for (name, color) in painted.named {
                set_vec3(gl, program, name, color);
            }
            if let Some(at) = program.uniforms.get("uPalette") {
                gl.uniform_3_f32_slice(Some(at), painted.ring.as_flattened());
            }
            f("uPalShift", painted.shift);

            let motion = Motion::new(music);
            let [x, y] = motion.shake;
            set_vec2(gl, program, "uShake", x, y);

            if let Some(at) = program.uniforms.get("uDioramaView") {
                let focus = self
                    .depth_shown
                    .as_ref()
                    .map_or([0.5, 0.5, 0.5], |depth| depth.focus);
                let aspect = width as f32 / height.max(1) as f32;
                let camera = Camera::new(music, seed, focus, aspect, hit(music));
                gl.uniform_matrix_4_f32_slice(Some(at), false, &camera.view);
                let [x, y, z, yaw] = camera.eye;
                if let Some(at) = program.uniforms.get("uDioramaEye") {
                    gl.uniform_4_f32(Some(at), x, y, z, yaw);
                }
            }
            let [through, strength] = self.shatter.now(music);
            set_vec2(gl, program, "uDioramaShatter", through, strength);

            // Orrery's camera and orbits, once a frame (orrery.rs).
            if let Some(at) = program.uniforms.get("uOrreryEye") {
                let cue = &parts.cue;
                let rig = orrery::Rig::new(&orrery::Input {
                    beats: music.beats,
                    beat_seconds: music.beat_seconds,
                    section: music
                        .section
                        .as_ref()
                        .map_or(0.0, |section| section.group as f32),
                    seed,
                    scene_time: showing.map_or(0.0, |showing| showing.age),
                    cue_in: cue.until,
                    cue_build: cue.build,
                    cue_since: cue.since,
                    cue_landed: cue.landed,
                    drop: music.drop,
                    hit: hit(music),
                    snare: parts.snare,
                    bass: parts.bass,
                });
                let [x, y, z, w] = rig.eye;
                gl.uniform_4_f32(Some(at), x, y, z, w);
                set_vec4(gl, program, "uOrreryRight", rig.right);
                set_vec4(gl, program, "uOrreryUp", rig.up);
                set_vec4(gl, program, "uOrreryForward", rig.forward);
                set_vec4(gl, program, "uOrreryMoment", rig.moment);
                set_vec4(gl, program, "uOrreryMore", rig.more);
                set_vec4(gl, program, "uOrreryBuild", rig.build);
                if let Some(at) = program.uniforms.get("uOrreryOrbits") {
                    gl.uniform_4_f32_slice(Some(at), rig.orbits.as_flattened());
                }
                let hot = painted
                    .named
                    .iter()
                    .find(|(name, _)| *name == "uColorHot")
                    .map_or([1.0; 3], |(_, color)| *color);
                let rgba = self
                    .cover_shown
                    .as_ref()
                    .map_or(&[][..], |cover| &cover.rgba[..]);
                set_vec4(gl, program, "uOrreryCover", orrery::cover_light(rgba, hot));
            }
        }
    }

    /// Read the screen as it is now (after the UI is drawn on top): RGBA,
    /// top row first.
    pub fn read_screen(gl: &Gl, (width, height): (u32, u32)) -> Vec<u8> {
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let saved = Saved::save(gl);
        unsafe {
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
        }
        saved.restore(gl);
        // GL's rows run bottom up.
        let row = width as usize * 4;
        let mut flipped = Vec::with_capacity(pixels.len());
        for line in pixels.chunks_exact(row).rev() {
            flipped.extend_from_slice(line);
        }
        flipped
    }

    /// Free every GL object.
    pub fn delete(self, gl: &Gl) {
        self.sims.delete(gl);
        unsafe {
            if let Some((buffer, _, _)) = self.depth_buffer {
                gl.delete_renderbuffer(buffer);
            }
            let programs = self
                .scenes
                .into_iter()
                .flatten()
                .flat_map(|programs| programs.main.into_iter().chain(programs.layers))
                .chain(self.relief)
                .chain([self.bright, self.blur, self.final_pass, self.present])
                .chain(self.film);
            let programs = programs
                .chain(self.changes.into_iter().flatten())
                .chain(self.shards);
            for program in programs {
                gl.delete_program(program.program);
            }
            for target in self
                .slots
                .into_iter()
                .flat_map(|slot| slot.targets)
                .chain(self.bloom)
                .chain([self.picture, self.shard_field])
            {
                gl.delete_framebuffer(target.framebuffer);
                gl.delete_texture(target.texture);
            }
            for texture in [
                self.spectrum,
                self.history,
                self.wave,
                self.noise,
                self.fbm,
                self.score,
                self.cover,
                self.depth,
                self.montage,
            ] {
                gl.delete_texture(texture);
            }
            gl.delete_framebuffer(self.mosh);
            gl.delete_vertex_array(self.vao);
        }
    }
}

/// How a scene's frames came alone since the last report, for its entry
/// in `Renderer::sizes`: " (52 fps, 4% late)", or nothing if none did.
fn seen_line(seen: Seen) -> String {
    if seen.frames == 0 || seen.seconds <= 0.0 {
        return String::new();
    }
    let fps = seen.frames as f32 / seen.seconds;
    let late = seen.late as f32 * 100.0 / seen.frames as f32;
    if seen.late > 0 {
        format!(" ({fps:.0} fps, {late:.0}% late)")
    } else {
        format!(" ({fps:.0} fps)")
    }
}

/// Whether `scene` can show: its shaders `compiled`, its layers' too;
/// Diorama's `relief` mesh too, and the cover with its `depth`.
fn ready(scene: usize, compiled: bool, relief: bool, depth: bool) -> bool {
    compiled && (scene != DIORAMA || (relief && depth))
}

/// The GL state Skia may rely on, saved before we draw and put back after.
struct Saved {
    framebuffer: Option<glow::Framebuffer>,
    viewport: [i32; 4],
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    array_buffer: Option<glow::Buffer>,
    unpack_buffer: Option<glow::Buffer>,
    pack_buffer: Option<glow::Buffer>,
    active_texture: u32,
    textures: [Option<glow::Texture>; UNITS],
    samplers: [Option<glow::Sampler>; UNITS],
    renderbuffer: Option<glow::Renderbuffer>,
    depth_func: u32,
    depth_mask: bool,
    depth_clear: f32,
    depth_range: [f32; 2],
    /// Front and back stencil write masks, and the stencil clear value.
    stencil_mask: [u32; 2],
    stencil_clear: i32,
    blend: bool,
    blend_func: [u32; 4],
    blend_equation: [u32; 2],
    scissor: bool,
    depth: bool,
    stencil: bool,
    cull: bool,
    dither: bool,
    color_mask: [bool; 4],
    clear_color: [f32; 4],
    unpack_alignment: i32,
    unpack_row_length: i32,
    pack_alignment: i32,
}

impl Saved {
    fn save(gl: &Gl) -> Self {
        unsafe {
            let mut viewport = [0; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let active_texture = gl.get_parameter_i32(glow::ACTIVE_TEXTURE) as u32;
            let mut textures = [None; UNITS];
            let mut samplers = [None; UNITS];
            for unit in 0..UNITS {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                textures[unit] = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
                samplers[unit] = gl.get_parameter_sampler(glow::SAMPLER_BINDING);
            }
            gl.active_texture(active_texture);
            let mut clear_color = [0.0; 4];
            gl.get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut clear_color);
            let mut depth_clear = [1.0];
            gl.get_parameter_f32_slice(glow::DEPTH_CLEAR_VALUE, &mut depth_clear);
            let mut depth_range = [0.0, 1.0];
            gl.get_parameter_f32_slice(glow::DEPTH_RANGE, &mut depth_range);
            let enum_of = |name| gl.get_parameter_i32(name) as u32;
            Self {
                framebuffer: gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING),
                viewport,
                program: gl.get_parameter_program(glow::CURRENT_PROGRAM),
                vao: gl.get_parameter_vertex_array(glow::VERTEX_ARRAY_BINDING),
                array_buffer: gl.get_parameter_buffer(glow::ARRAY_BUFFER_BINDING),
                unpack_buffer: gl.get_parameter_buffer(glow::PIXEL_UNPACK_BUFFER_BINDING),
                pack_buffer: gl.get_parameter_buffer(glow::PIXEL_PACK_BUFFER_BINDING),
                active_texture,
                textures,
                samplers,
                renderbuffer: gl.get_parameter_renderbuffer(glow::RENDERBUFFER_BINDING),
                depth_func: enum_of(glow::DEPTH_FUNC),
                depth_mask: gl.get_parameter_bool(glow::DEPTH_WRITEMASK),
                depth_clear: depth_clear[0],
                depth_range,
                stencil_mask: [
                    enum_of(glow::STENCIL_WRITEMASK),
                    enum_of(glow::STENCIL_BACK_WRITEMASK),
                ],
                stencil_clear: gl.get_parameter_i32(glow::STENCIL_CLEAR_VALUE),
                blend: gl.is_enabled(glow::BLEND),
                blend_func: [
                    enum_of(glow::BLEND_SRC_RGB),
                    enum_of(glow::BLEND_DST_RGB),
                    enum_of(glow::BLEND_SRC_ALPHA),
                    enum_of(glow::BLEND_DST_ALPHA),
                ],
                blend_equation: [
                    enum_of(glow::BLEND_EQUATION_RGB),
                    enum_of(glow::BLEND_EQUATION_ALPHA),
                ],
                scissor: gl.is_enabled(glow::SCISSOR_TEST),
                depth: gl.is_enabled(glow::DEPTH_TEST),
                stencil: gl.is_enabled(glow::STENCIL_TEST),
                cull: gl.is_enabled(glow::CULL_FACE),
                dither: gl.is_enabled(glow::DITHER),
                color_mask: gl.get_parameter_bool_array::<4>(glow::COLOR_WRITEMASK),
                clear_color,
                unpack_alignment: gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
                unpack_row_length: gl.get_parameter_i32(glow::UNPACK_ROW_LENGTH),
                pack_alignment: gl.get_parameter_i32(glow::PACK_ALIGNMENT),
            }
        }
    }

    fn restore(&self, gl: &Gl) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.framebuffer);
            let [x, y, width, height] = self.viewport;
            gl.viewport(x, y, width, height);
            gl.use_program(self.program);
            gl.bind_vertex_array(self.vao);
            gl.bind_buffer(glow::ARRAY_BUFFER, self.array_buffer);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, self.unpack_buffer);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, self.pack_buffer);
            for unit in 0..UNITS {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, self.textures[unit]);
                gl.bind_sampler(unit as u32, self.samplers[unit]);
            }
            gl.active_texture(self.active_texture);
            gl.bind_renderbuffer(glow::RENDERBUFFER, self.renderbuffer);
            gl.depth_func(self.depth_func);
            gl.depth_mask(self.depth_mask);
            gl.clear_depth_f32(self.depth_clear);
            let [near, far] = self.depth_range;
            gl.depth_range_f32(near, far);
            let [front, back] = self.stencil_mask;
            gl.stencil_mask_separate(glow::FRONT, front);
            gl.stencil_mask_separate(glow::BACK, back);
            gl.clear_stencil(self.stencil_clear);
            let toggle = |capability, on: bool| {
                if on {
                    gl.enable(capability);
                } else {
                    gl.disable(capability);
                }
            };
            toggle(glow::BLEND, self.blend);
            toggle(glow::SCISSOR_TEST, self.scissor);
            toggle(glow::DEPTH_TEST, self.depth);
            toggle(glow::STENCIL_TEST, self.stencil);
            toggle(glow::CULL_FACE, self.cull);
            toggle(glow::DITHER, self.dither);
            let [src_rgb, dst_rgb, src_alpha, dst_alpha] = self.blend_func;
            gl.blend_func_separate(src_rgb, dst_rgb, src_alpha, dst_alpha);
            gl.blend_equation_separate(self.blend_equation[0], self.blend_equation[1]);
            let [r, g, b, a] = self.color_mask;
            gl.color_mask(r, g, b, a);
            let [r, g, b, a] = self.clear_color;
            gl.clear_color(r, g, b, a);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, self.unpack_alignment);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, self.unpack_row_length);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, self.pack_alignment);
        }
    }
}

unsafe fn program(gl: &Gl, vertex: &str, fragment: &str) -> Result<Program, String> {
    // A film's `--shaders`: the files an author is editing, read at run time.
    #[cfg(feature = "film")]
    let rewritten = (
        super::offline::shaders::rewrite(vertex),
        super::offline::shaders::rewrite(fragment),
    );
    #[cfg(feature = "film")]
    let (vertex, fragment) = (&*rewritten.0, &*rewritten.1);
    unsafe {
        let shader = |kind, source: &str| {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if gl.get_shader_compile_status(shader) {
                Ok(shader)
            } else {
                let log = gl.get_shader_info_log(shader);
                gl.delete_shader(shader);
                Err(log)
            }
        };
        let vertex = shader(glow::VERTEX_SHADER, vertex)?;
        let fragment = match shader(glow::FRAGMENT_SHADER, fragment) {
            Ok(fragment) => fragment,
            Err(error) => {
                gl.delete_shader(vertex);
                return Err(error);
            }
        };
        let program = gl.create_program()?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(log);
        }
        let mut uniforms = HashMap::new();
        for index in 0..gl.get_active_uniforms(program) {
            if let Some(active) = gl.get_active_uniform(program, index)
                && let Some(location) = gl.get_uniform_location(program, &active.name)
            {
                let name = active.name.trim_end_matches("[0]").to_owned();
                uniforms.insert(name, location);
            }
        }
        Ok(Program { program, uniforms })
    }
}

unsafe fn data_texture(
    gl: &Gl,
    width: i32,
    height: i32,
    format: u32,
    repeat: bool,
) -> Option<glow::Texture> {
    unsafe {
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        let pixel = if format == glow::R8 {
            glow::RED
        } else {
            glow::RGBA
        };
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            format as i32,
            width,
            height,
            0,
            pixel,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        let wrap = if repeat {
            glow::REPEAT
        } else {
            glow::CLAMP_TO_EDGE
        };
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, wrap as i32);
        Some(texture)
    }
}

unsafe fn upload(
    gl: &Gl,
    texture: glow::Texture,
    width: i32,
    height: i32,
    format: u32,
    pixels: &[u8],
) {
    unsafe {
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            width,
            height,
            format,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(pixels)),
        );
    }
}

pub(super) unsafe fn target(gl: &Gl, width: i32, height: i32) -> Option<Target> {
    unsafe {
        let texture = data_texture(gl, width, height, glow::RGBA8, false)?;
        let framebuffer = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(texture),
            0,
        );
        Some(Target {
            texture,
            framebuffer,
            width,
            height,
        })
    }
}

unsafe fn resize(gl: &Gl, target: &mut Target, width: i32, height: i32) {
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(target.texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width,
            height,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        target.width = width;
        target.height = height;
    }
}

unsafe fn bind_target(gl: &Gl, target: &Target) {
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target.framebuffer));
        gl.viewport(0, 0, target.width, target.height);
    }
}

/// Draw into `target`, all of it: what it held is not needed.
pub(super) unsafe fn begin_pass(gl: &Gl, target: &Target) {
    unsafe {
        bind_target(gl, target);
        gl.invalidate_framebuffer(glow::FRAMEBUFFER, &[glow::COLOR_ATTACHMENT0]);
    }
}

/// Draw a scene into `target`, all of it, with `depth` lent to it as its
/// depth buffer for the frame (cleared), if given.
unsafe fn begin_scene_pass(gl: &Gl, target: &Target, depth: Option<glow::Renderbuffer>) {
    unsafe {
        let Some(depth) = depth else {
            begin_pass(gl, target);
            return;
        };
        bind_target(gl, target);
        gl.framebuffer_renderbuffer(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::RENDERBUFFER,
            Some(depth),
        );
        gl.invalidate_framebuffer(
            glow::FRAMEBUFFER,
            &[glow::COLOR_ATTACHMENT0, glow::DEPTH_ATTACHMENT],
        );
        gl.depth_mask(true);
        gl.clear_depth_f32(1.0);
        gl.clear(glow::DEPTH_BUFFER_BIT);
    }
}

/// The blending and depth test `layer` draws with. The renderer's saved
/// state (`Saved`) covers all of it; `draw_scene` turns both off after.
unsafe fn set_layer_state(gl: &Gl, layer: &Layer) {
    unsafe {
        // The target's alpha stays as the scene drew it, except opaque.
        let blend = match layer.blend {
            Blend::Opaque => None,
            Blend::Add => Some((glow::ONE, glow::ONE)),
            Blend::Alpha => Some((glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA)),
            Blend::Screen => Some((glow::ONE, glow::ONE_MINUS_SRC_COLOR)),
        };
        match blend {
            Some((source, destination)) => {
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                gl.blend_func_separate(source, destination, glow::ZERO, glow::ONE);
            }
            None => gl.disable(glow::BLEND),
        }
        if layer.depth {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(layer.blend == Blend::Opaque);
        } else {
            gl.disable(glow::DEPTH_TEST);
        }
    }
}

/// A layer's vertex and fragment shaders, whole (`scenes::Layer`): the
/// lab's `layerSources` puts them together the same way.
fn layer_sources(spec: &SceneSpec, layer: &Layer) -> (String, String) {
    let scene = match (&spec.shader, layer.with_scene) {
        (Some(shader), true) => format!("#line 1\n{}\n", shader.source),
        _ => String::new(),
    };
    (
        format!(
            "#version 300 es\n#define LAYER\n{COMMON}\n{HELPERS}\n{LAYER_VERTEX}\n{scene}#line 1\n{}",
            layer.vertex.source
        ),
        format!(
            "#version 300 es\n#define LAYER\n{COMMON}\n{LAYER_FRAGMENT}\n{HELPERS}\n#line 1\n{}",
            layer.fragment.source
        ),
    )
}

pub(super) unsafe fn bind_texture(
    gl: &Gl,
    program: &Program,
    name: &str,
    unit: u32,
    texture: glow::Texture,
) {
    unsafe {
        if let Some(at) = program.uniforms.get(name) {
            gl.active_texture(glow::TEXTURE0 + unit);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.uniform_1_i32(Some(at), unit as i32);
        }
    }
}

pub(super) unsafe fn set_f32(gl: &Gl, program: &Program, name: &str, value: f32) {
    unsafe {
        if let Some(at) = program.uniforms.get(name) {
            gl.uniform_1_f32(Some(at), value);
        }
    }
}

unsafe fn set_vec3(gl: &Gl, program: &Program, name: &str, [x, y, z]: [f32; 3]) {
    unsafe {
        if let Some(at) = program.uniforms.get(name) {
            gl.uniform_3_f32(Some(at), x, y, z);
        }
    }
}

unsafe fn set_vec2(gl: &Gl, program: &Program, name: &str, x: f32, y: f32) {
    unsafe {
        if let Some(at) = program.uniforms.get(name) {
            gl.uniform_2_f32(Some(at), x, y);
        }
    }
}

pub(super) unsafe fn set_vec4(gl: &Gl, program: &Program, name: &str, [x, y, z, w]: [f32; 4]) {
    unsafe {
        if let Some(at) = program.uniforms.get(name) {
            gl.uniform_4_f32(Some(at), x, y, z, w);
        }
    }
}

pub(super) unsafe fn fullscreen(gl: &Gl) {
    unsafe {
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
    }
}

/// 256 × 256 random values; green is red moved by (37, 17), for `noise3`.
/// The same numbers as the lab's `noisePixels`.
pub fn noise_pixels() -> Vec<u8> {
    const SIDE: usize = 256;
    let mut state: u32 = 0x2545_f491;
    let red: Vec<u8> = (0..SIDE * SIDE)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect();
    let mut pixels = vec![0u8; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = (y * SIDE + x) * 4;
            pixels[at] = red[y * SIDE + x];
            pixels[at + 1] = red[((y + 17) % SIDE) * SIDE + (x + 37) % SIDE];
            pixels[at + 3] = 255;
        }
    }
    pixels
}

/// The side of the fractal noise texture (`uFbm`), and the units it spans.
/// Its first octave has a random value at each whole unit.
const FBM_SIDE: usize = 256;
const FBM_UNITS: usize = 8;

/// Fractal noise worked out ahead, so a scene reads in one go what took it
/// four reads and a loop: red is the value (0 to 1), green and blue its
/// slope across and up (0.5 is flat, ±8 at the ends), and alpha a second
/// value: the same noise turned a quarter and moved, so one read gives two
/// that don't follow each other (`fbm2`). Four octaves of smooth noise,
/// each finer and turned from the last, as `fbm` used to make them at
/// every pixel: 2.24 times finer and 26.6° round, then twice as fine and a
/// quarter turn, twice. The turns have whole numbers in them, so every
/// octave still repeats with the texture and it tiles without seams. The
/// same numbers as the lab's `fbmPixels`.
pub fn fbm_pixels() -> Vec<u8> {
    let per_unit = (FBM_SIDE / FBM_UNITS) as f64;
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut pixels = vec![0u8; FBM_SIDE * FBM_SIDE * 4];
    for row in 0..FBM_SIDE {
        for column in 0..FBM_SIDE {
            let x = (column as f64 + 0.5) / per_unit;
            let y = (row as f64 + 0.5) / per_unit;
            let (value, across, up) = fbm_at(x, y);
            // A quarter turn (x, y → −y, x), moved; the 8 keeps it positive
            // and changes nothing, as the noise repeats every 8.
            let (turned, _, _) = fbm_at(8.0 - y + 3.3, x + 1.9);
            let at = (row * FBM_SIDE + column) * 4;
            pixels[at] = byte(value);
            pixels[at + 1] = byte(0.5 + across / 8.0);
            pixels[at + 2] = byte(0.5 + up / 8.0);
            pixels[at + 3] = byte(turned);
        }
    }
    pixels
}

/// `fbm_pixels`' noise at (x, y), 0 to 1, and its slope across and up.
fn fbm_at(x: f64, y: f64) -> (f64, f64, f64) {
    // Each octave's turn from the first, as rows: (2 −1; 1 2), then
    // (0 −2; 2 0) times the one before, twice.
    const TURNS: [[[f64; 2]; 2]; 4] = [
        [[1.0, 0.0], [0.0, 1.0]],
        [[2.0, -1.0], [1.0, 2.0]],
        [[-2.0, -4.0], [4.0, -2.0]],
        [[-8.0, 4.0], [-4.0, -8.0]],
    ];
    const TOTAL: f64 = 0.5 + 0.25 + 0.125 + 0.0625;
    let (mut value, mut across, mut up) = (0.0, 0.0, 0.0);
    let mut amplitude = 0.5;
    for (octave, [[a, b], [c, d]]) in TURNS.into_iter().enumerate() {
        // A different offset each octave, so their grids don't line up.
        let shift = octave as f64 * 0.37;
        let (n, nx, ny) = smooth_noise(
            octave as u32,
            a * x + b * y + shift,
            c * x + d * y + shift * 1.7,
        );
        value += amplitude * n;
        across += amplitude * (a * nx + c * ny);
        up += amplitude * (b * nx + d * ny);
        amplitude *= 0.5;
    }
    (value / TOTAL, across / TOTAL, up / TOTAL)
}

/// Smooth value noise for `fbm_pixels`, repeating every `FBM_UNITS`: the
/// value at (x, y) and its slope across and up.
fn smooth_noise(octave: u32, x: f64, y: f64) -> (f64, f64, f64) {
    let cells = FBM_UNITS as i64;
    let lattice = |cx: f64, cy: f64| {
        let cx = (cx as i64).rem_euclid(cells) as u32;
        let cy = (cy as i64).rem_euclid(cells) as u32;
        unit(hash(hash(octave).wrapping_add(cy)).wrapping_add(cx))
    };
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (dx, dy) = (6.0 * fx * (1.0 - fx), 6.0 * fy * (1.0 - fy));
    let a = lattice(ix, iy);
    let b = lattice(ix + 1.0, iy);
    let c = lattice(ix, iy + 1.0);
    let d = lattice(ix + 1.0, iy + 1.0);
    let twist = a - b - c + d;
    (
        a + (b - a) * ux + (c - a) * uy + twist * ux * uy,
        dx * ((b - a) + twist * uy),
        dy * ((c - a) + twist * ux),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diorama_waits_for_the_cover_depth() {
        assert_eq!(SCENES[DIORAMA].name, "Diorama");
        assert!(!ready(DIORAMA, true, true, false));
        assert!(!ready(DIORAMA, true, false, true));
        assert!(ready(DIORAMA, true, true, true));
        // Every other scene goes on without it, but not uncompiled.
        let other = (DIORAMA + 1) % SCENES.len();
        assert!(ready(other, true, false, false));
        assert!(!ready(other, false, true, true));
    }

    #[test]
    fn a_scene_report_says_how_its_frames_came() {
        assert_eq!(seen_line(Seen::default()), "");
        let seen = Seen {
            frames: 1560,
            seconds: 30.0,
            late: 62,
        };
        assert_eq!(seen_line(seen), " (52 fps, 4% late)");
        let seen = Seen {
            frames: 600,
            seconds: 10.0,
            late: 0,
        };
        assert_eq!(seen_line(seen), " (60 fps)");
    }

    #[test]
    fn a_layer_gets_what_a_scene_gets() {
        for spec in SCENES {
            for layer in spec.layers {
                let (vertex, fragment) = layer_sources(spec, layer);
                for source in [&vertex, &fragment] {
                    assert!(source.starts_with("#version 300 es\n#define LAYER\n"));
                    assert!(source.contains(COMMON) && source.contains(HELPERS));
                }
                assert!(vertex.contains(LAYER_VERTEX) && vertex.ends_with(layer.vertex.source));
                assert!(fragment.contains(LAYER_FRAGMENT));
                assert!(fragment.ends_with(layer.fragment.source));
                // The scene's own file, in the vertex shader alone.
                if let Some(shader) = spec.shader {
                    let scene = shader.source;
                    assert_eq!(vertex.contains(scene), layer.with_scene, "{}", spec.name);
                    assert!(!fragment.contains(scene), "{}", spec.name);
                }
            }
        }
    }

    #[test]
    fn the_noise_matches_the_lab() {
        let pixels = noise_pixels();
        // Spot values the lab's generator gives for the same seed.
        assert_eq!(pixels.len(), 256 * 256 * 4);
        assert_eq!(pixels[3], 255);
        assert_eq!(pixels[1], pixels[(17 * 256 + 37) * 4]);
    }

    #[test]
    fn the_fractal_noise_matches_the_lab() {
        let pixels = fbm_pixels();
        assert_eq!(pixels.len(), FBM_SIDE * FBM_SIDE * 4);
        // Spot values the lab's `fbmPixels` gives.
        assert_eq!(&pixels[..4], &[56, 147, 119, 95]);
        let middle = (128 * FBM_SIDE + 77) * 4;
        assert_eq!(&pixels[middle..middle + 4], &[182, 104, 150, 149]);
    }

    #[test]
    fn the_fractal_noise_tiles_and_its_slope_is_right() {
        let pixels = fbm_pixels();
        let value = |column: usize, row: usize| f32::from(pixels[(row * FBM_SIDE + column) * 4]);
        // Across the seam the values run on as smoothly as anywhere else.
        let mut steepest_inside: f32 = 0.0;
        let mut steepest_seam: f32 = 0.0;
        for row in 0..FBM_SIDE {
            for column in 0..FBM_SIDE - 1 {
                steepest_inside =
                    steepest_inside.max((value(column + 1, row) - value(column, row)).abs());
            }
            steepest_seam = steepest_seam.max((value(0, row) - value(FBM_SIDE - 1, row)).abs());
        }
        assert!(
            steepest_seam <= steepest_inside,
            "{steepest_seam} > {steepest_inside}"
        );
        // The stored slope agrees with how the value changes, everywhere.
        let texel = 1.0 / (FBM_SIDE / FBM_UNITS) as f32;
        let mut worst: f32 = 0.0;
        for row in (8..FBM_SIDE - 8).step_by(7) {
            for column in (8..FBM_SIDE - 8).step_by(5) {
                let stored = |channel: usize| {
                    (f32::from(pixels[(row * FBM_SIDE + column) * 4 + channel]) / 255.0 - 0.5) * 8.0
                };
                let across =
                    (value(column + 1, row) - value(column - 1, row)) / 255.0 / (2.0 * texel);
                let up = (value(column, row + 1) - value(column, row - 1)) / 255.0 / (2.0 * texel);
                worst = worst
                    .max((across - stored(1)).abs())
                    .max((up - stored(2)).abs());
            }
        }
        assert!(worst < 0.6, "slopes off by {worst}");
    }
}
