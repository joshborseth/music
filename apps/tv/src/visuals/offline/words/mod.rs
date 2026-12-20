//! A film's lyrics, drawn into it: big, solid, and in time (`stage.rs`),
//! over the scene the renderer drew. Only films have them (the TV shows its
//! own quiet subtitles over its live scenes), so they may cost what they
//! like, and the TV's window has nothing to redraw while they move.
//!
//! - `timing.rs` finds when each word of a line is sung.
//! - `font.rs` turns the app's font into distance fields.
//! - `stage.rs` deals the words into cards and says where every letter is.
//! - This file draws them: each letter a solid its pixels walk to
//!   (`words_letter.frag`), several times a frame while they move fast, for
//!   motion blur; the light they throw (`words_blur.frag`); and all of it
//!   over the scene, which makes way (`words.frag`).

mod font;
mod stage;
mod timing;

use std::collections::HashMap;

use glow::HasContext;
use serde::Deserialize;

use self::font::{Font, Letters, TEXELS};
use self::stage::{DISTANCE, Direction, Drawn, Ink, Stage, Style};
use self::timing::{Line, Onsets};
use super::super::gpu::{self, Program};
use super::super::look::Painted;
use crate::catalog::{Analysis, LyricLine};

/// The fonts the app carries.
const BOLD: &[u8] = include_bytes!("../../../../ui/fonts/InterDisplay-ExtraBold.ttf");

const FULLSCREEN: &str = include_str!("../../shaders/fullscreen.vert");
const LETTER_VERTEX: &str = include_str!("../../shaders/words_letter.vert");
const LETTER: &str = include_str!("../../shaders/words_letter.frag");
const BLUR: &str = include_str!("../../shaders/words_blur.frag");
const OVER: &str = include_str!("../../shaders/words.frag");
/// One moment of the words, as it is.
const COPY: &str = "#version 300 es
precision highp float;
uniform highp sampler2D uPicture;
in highp vec2 vUv;
out vec4 fragColor;
void main() {
  fragColor = texture(uPicture, vUv);
}
";

/// The distance fields' picture: its width, and the room between letters.
const FIELD_WIDTH: usize = 4096;
const GUTTER: usize = 2;
/// The words' light is blurred at this fraction of the screen.
const HALO: i32 = 8;
/// The shutter stays open this much of a frame, and at most this many
/// moments of it are drawn.
const SHUTTER: f64 = 0.7;
const MOST_MOMENTS: usize = 10;
/// Pixels a letter may move between two of them.
const MOMENT_PIXELS: f32 = 6.0;
/// Letters that move further than this in a frame, in pixels, are drawn at
/// half the size: nobody can see it, and it costs a quarter.
const FAST_PIXELS: f32 = 36.0;

/// What `--script` holds (`apps/server/src/film/script.ts` writes it): the song's timed lines, and what whoever directs
/// the film wants of them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    /// None shows no words.
    #[serde(default)]
    lines: Vec<LyricLine>,
    /// `slam`, `groove`, `drift`, or none for each section's own.
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    key_words: Vec<String>,
}

impl Script {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|error| error.to_string())
    }
}

/// The words of one song, ready to draw.
pub struct Words {
    lines: Vec<Line>,
    stage: Stage,
    letters: Letters,
    /// Each letter's corner in the fields' picture, in texels.
    cells: Vec<[usize; 2]>,
    field: glow::Texture,
    field_height: usize,
    letter: Program,
    copy: Program,
    blur: Program,
    over: Program,
    vao: glow::VertexArray,
    /// The scene as it was drawn, with smaller copies.
    scene: Picture,
    /// The words of a frame, every letter.
    words: Picture,
    /// One moment of the letters that move, and their moments together:
    /// the screen's size, and half of it.
    moving: [[Picture; 2]; 2],
    halo: [Picture; 2],
    width: i32,
    height: i32,
    seconds: f64,
}

/// A texture to draw into, and its smaller copies.
struct Picture {
    texture: glow::Texture,
    framebuffer: glow::Framebuffer,
    width: i32,
    height: i32,
}

impl Picture {
    unsafe fn new(
        gl: &glow::Context,
        (width, height): (i32, i32),
        format: u32,
        levels: i32,
    ) -> Result<Self, String> {
        unsafe {
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(glow::TEXTURE_2D, levels, format, width, height);
            for (name, value) in [
                (
                    glow::TEXTURE_MIN_FILTER,
                    if levels > 1 {
                        glow::LINEAR_MIPMAP_LINEAR
                    } else {
                        glow::LINEAR
                    },
                ),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            let framebuffer = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!("a picture for the words is incomplete ({status:#x})"));
            }
            Ok(Self {
                texture,
                framebuffer,
                width,
                height,
            })
        }
    }

    unsafe fn begin(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.viewport(0, 0, self.width, self.height);
        }
    }

    unsafe fn shrink(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.generate_mipmap(glow::TEXTURE_2D);
        }
    }

    unsafe fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}

impl Words {
    /// Times and lays out `script`'s lines for the song of `samples`
    /// (mono, `rate` a second), and readies the drawing.
    pub fn new(
        gl: &glow::Context,
        script: &Script,
        analysis: &Analysis,
        samples: &[f32],
        rate: u32,
        (width, height): (u32, u32),
    ) -> Result<Self, String> {
        let direction = Direction {
            style: match script.style.as_deref() {
                None | Some("auto") => None,
                Some("slam") => Some(Style::Slam),
                Some("groove") => Some(Style::Groove),
                Some("drift") => Some(Style::Drift),
                Some(other) => return Err(format!("no style {other}")),
            },
            key_words: script
                .key_words
                .iter()
                .map(|word| word.to_lowercase())
                .collect(),
        };
        let lines = if script.lines.is_empty() {
            Vec::new()
        } else {
            timing::time(&script.lines, &Onsets::hear(samples, rate), analysis)
        };
        let font = Font::parse(BOLD).ok_or("the words' font can't be read")?;
        let text = lines
            .iter()
            .flat_map(|line| &line.words)
            .flat_map(|word| [word.text.clone(), word.text.to_uppercase()])
            .collect::<String>()
            .replace(['’', '‘'], "'");
        let mut letters = Letters::new(font, text.chars());
        let stage = Stage::new(&lines, analysis, &direction, &mut letters);

        let (cells, field_height) = pack(&letters);
        let (width, height) = (width as i32, height as i32);
        unsafe {
            let field = upload_fields(gl, &letters, &cells, field_height)?;
            let compile = |name: &str, vertex: &str, fragment: &str| {
                gpu::program(gl, vertex, fragment).map_err(|error| format!("{name}: {error}"))
            };
            let full = format!("#version 300 es\n{FULLSCREEN}");
            let half = (width / HALO, height / HALO);
            let pair = |part: i32| Picture::new(gl, (width / part, height / part), glow::RGBA16F, 1);
            Ok(Self {
                lines,
                stage,
                letters,
                cells,
                field,
                field_height,
                letter: compile("words_letter", LETTER_VERTEX, LETTER)?,
                copy: compile("copy", &full, COPY)?,
                blur: compile("words_blur.frag", &full, BLUR)?,
                over: compile("words.frag", &full, OVER)?,
                vao: gl.create_vertex_array()?,
                scene: Picture::new(gl, (width, height), glow::RGBA8, 8)?,
                words: Picture::new(gl, (width, height), glow::RGBA16F, 5)?,
                moving: [
                    [pair(1)?, pair(1)?],
                    [pair(2)?, pair(2)?],
                ],
                halo: [
                    Picture::new(gl, half, glow::RGBA16F, 1)?,
                    Picture::new(gl, half, glow::RGBA16F, 5)?,
                ],
                width,
                height,
                seconds: analysis.duration_seconds.max(1.0),
            })
        }
    }

    /// Each word and when it is sung, for `--values`.
    pub fn json(&self) -> serde_json::Value {
        self.lines
            .iter()
            .flat_map(|line| &line.words)
            .map(|word| serde_json::json!({ "text": word.text, "start": word.start, "end": word.end }))
            .collect()
    }

    /// Draws frame `t` seconds into the song over `screen`, the picture the
    /// renderer left there. `dt` is a frame's length, `kick` the kick's
    /// pulse.
    pub unsafe fn draw(
        &self,
        gl: &glow::Context,
        screen: glow::Framebuffer,
        t: f64,
        dt: f64,
        kick: f32,
        paint: &Painted,
    ) {
        let texted = self.stage.shows(t);
        let color = |name: &str| {
            paint
                .named
                .iter()
                .find(|(named, _)| *named == name)
                .map_or([1.0; 3], |(_, color)| *color)
        };
        let inks = Inks::new(
            color("uColorHot"),
            color("uColorA"),
            color("uColorD"),
            color("uColorDeep"),
        );
        unsafe {
            gl.bind_vertex_array(Some(self.vao));
            for capability in [
                glow::SCISSOR_TEST,
                glow::DEPTH_TEST,
                glow::STENCIL_TEST,
                glow::DITHER,
                glow::CULL_FACE,
                glow::BLEND,
            ] {
                gl.disable(capability);
            }
            gl.color_mask(true, true, true, true);
            // The scene, copied off the screen.
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(screen));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.scene.framebuffer));
            gl.blit_framebuffer(
                0,
                0,
                self.width,
                self.height,
                0,
                0,
                self.width,
                self.height,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            if texted {
                self.scene.shrink(gl);
                self.draw_words(gl, t, dt, kick, &inks);
            }
            self.draw_over(gl, screen, t, texted, &inks);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            for unit in 0..3 {
                gl.active_texture(glow::TEXTURE0 + unit);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.active_texture(glow::TEXTURE0);
        }
    }

    /// The words, every moment the shutter is open, into `words`, and
    /// their light into `halo`.
    unsafe fn draw_words(&self, gl: &glow::Context, t: f64, dt: f64, kick: f32, inks: &Inks) {
        let opens = t - dt * SHUTTER / 2.0;
        let at = |part: f64| {
            self.stage
                .letters(opens + dt * SHUTTER * part, kick, &self.letters)
        };
        // The letters that stand are drawn once; only the others, as often
        // as the fastest of them needs.
        let (first, last) = (at(0.0), at(1.0));
        let moved: HashMap<u32, f32> = last
            .iter()
            .map(|letter| {
                let before = first.iter().find(|before| before.id == letter.id);
                // One that only just came moves as fast as any.
                let moved = before.map_or(FAST_PIXELS, |before| self.moved(before, letter));
                (letter.id, moved)
            })
            .collect();
        let moves = |letter: &Drawn| moved.get(&letter.id).is_none_or(|moved| *moved > MOMENT_PIXELS);
        let (moving, still): (Vec<_>, Vec<_>) = at(0.5).into_iter().partition(moves);
        unsafe {
            self.words.begin(gl);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.enable(glow::BLEND);
            self.draw_letters(gl, still.clone(), &self.words, inks);
            if !moving.is_empty() {
                let fastest = moved.values().copied().fold(0.0, f32::max);
                let moments = ((fastest / MOMENT_PIXELS).ceil() as usize).clamp(2, MOST_MOMENTS);
                let [moment, together] = &self.moving[usize::from(fastest > FAST_PIXELS)];
                together.begin(gl);
                gl.clear(glow::COLOR_BUFFER_BIT);
                for step in 0..moments {
                    let letters: Vec<Drawn> = at((step as f64 + 0.5) / moments as f64)
                        .into_iter()
                        .filter(moves)
                        .collect();
                    moment.begin(gl);
                    let [x, y, width, height] = self.bounds(&letters, moment);
                    gl.enable(glow::SCISSOR_TEST);
                    gl.scissor(x, y, width, height);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                    self.draw_letters(gl, letters, moment, inks);
                    // Added on, its share of the frame.
                    together.begin(gl);
                    let share = 1.0 / moments as f32;
                    gl.blend_color(share, share, share, share);
                    gl.blend_func(glow::CONSTANT_COLOR, glow::ONE);
                    self.copy(gl, moment);
                    gl.disable(glow::SCISSOR_TEST);
                }
                // In front of the letters that stand, or behind them.
                let middle = |letters: &[Drawn]| {
                    letters.iter().map(far).sum::<f32>() / letters.len().max(1) as f32
                };
                self.words.begin(gl);
                if still.is_empty() || middle(&moving) <= middle(&still) + 0.05 {
                    gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                } else {
                    gl.blend_func(glow::ONE_MINUS_DST_ALPHA, glow::ONE);
                }
                self.copy(gl, together);
            }
            gl.disable(glow::BLEND);
            self.words.shrink(gl);
            gl.use_program(Some(self.blur.program));
            for (from, to, step, level) in [
                (
                    &self.words,
                    &self.halo[0],
                    [1.0 / self.halo[0].width as f32, 0.0],
                    3.0,
                ),
                (
                    &self.halo[0],
                    &self.halo[1],
                    [0.0, 1.0 / self.halo[0].height as f32],
                    0.0,
                ),
            ] {
                to.begin(gl);
                gpu::bind_texture(gl, &self.blur, "uPicture", 0, from.texture);
                gpu::set_vec2(gl, &self.blur, "uStep", step[0], step[1]);
                gpu::set_f32(gl, &self.blur, "uLevel", level);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            self.halo[1].shrink(gl);
        }
    }

    unsafe fn copy(&self, gl: &glow::Context, from: &Picture) {
        unsafe {
            gl.use_program(Some(self.copy.program));
            gpu::bind_texture(gl, &self.copy, "uPicture", 0, from.texture);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// How far a letter goes between two places, in pixels.
    fn moved(&self, first: &Drawn, last: &Drawn) -> f32 {
        // Its origin and a corner, so a spin counts too.
        [[0.0, 0.0, 0.0], [0.6, 0.7, 0.0]]
            .map(|corner| {
                let (a, b) = (self.seen(first, corner), self.seen(last, corner));
                (a[0] - b[0]).hypot(a[1] - b[1])
            })
            .into_iter()
            .fold(0.0, f32::max)
    }

    /// The part of `target` that `drawn` may touch: its corner and size, in
    /// its pixels.
    fn bounds(&self, drawn: &[Drawn], target: &Picture) -> [i32; 4] {
        let middle = [self.width as f32 / 2.0, self.height as f32 / 2.0];
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for letter in drawn {
            let shape = &self.letters.all[letter.letter];
            for corner in 0..8 {
                let side = |axis: usize| {
                    shape.min[axis] + (corner >> axis & 1) as f32 * shape.size[axis] as f32 / TEXELS
                };
                let z = (corner >> 2 & 1) as f32 * (-letter.depth - 0.04) + 0.02;
                let seen = self.seen(letter, [side(0), side(1), z]);
                for axis in 0..2 {
                    low[axis] = low[axis].min(middle[axis] + seen[axis] - 2.0);
                    high[axis] = high[axis].max(middle[axis] + seen[axis] + 2.0);
                }
            }
        }
        let limit = [self.width as f32, self.height as f32];
        let low = [0, 1].map(|axis| low[axis].clamp(0.0, limit[axis]));
        let size = [0, 1].map(|axis| (high[axis].clamp(0.0, limit[axis]) - low[axis]).max(0.0));
        let part = target.width as f32 / self.width as f32;
        [
            (low[0] * part) as i32,
            (low[1] * part) as i32,
            (size[0] * part).ceil() as i32 + 1,
            (size[1] * part).ceil() as i32 + 1,
        ]
    }

    /// Where a letter's `point` shows, in pixels.
    fn seen(&self, letter: &Drawn, point: [f32; 3]) -> [f32; 2] {
        let [x, y, z] = letter.place.point(point);
        let scale = DISTANCE / (DISTANCE - z).max(0.05) * self.height as f32 / 2.0;
        [x * scale, y * scale]
    }

    /// Draws `drawn` into `target` (begun already), the furthest first, so
    /// the nearest covers it.
    unsafe fn draw_letters(
        &self,
        gl: &glow::Context,
        mut drawn: Vec<Drawn>,
        target: &Picture,
        inks: &Inks,
    ) {
        drawn.sort_by(|a, b| far(b).total_cmp(&far(a)));
        let program = &self.letter;
        let (width, height) = (target.width as f32, target.height as f32);
        unsafe {
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(program.program));
            gpu::bind_texture(gl, program, "uField", 0, self.field);
            gpu::bind_texture(gl, program, "uScene", 1, self.scene.texture);
            gpu::set_vec2(gl, program, "uScreen", width, height);
            gpu::set_f32(gl, program, "uDistance", DISTANCE);
            gpu::set_f32(gl, program, "uAspect", width / height);
            gpu::set_f32(gl, program, "uPixel", 2.0 / (height * DISTANCE));
            gpu::set_vec3(gl, program, "uHot", inks.hot);
            for letter in &drawn {
                let shape = &self.letters.all[letter.letter];
                if shape.size[0] == 0 {
                    continue;
                }
                let cell = self.cells[letter.letter];
                let [x, y] = shape.min;
                let across = shape.size[0] as f32 / TEXELS;
                let up = shape.size[1] as f32 / TEXELS;
                gpu::set_vec4(gl, program, "uBox", [x, y, x + across, y + up]);
                gpu::set_vec4(
                    gl,
                    program,
                    "uCell",
                    [
                        cell[0] as f32 / FIELD_WIDTH as f32,
                        cell[1] as f32 / self.field_height as f32,
                        TEXELS / FIELD_WIDTH as f32,
                        TEXELS / self.field_height as f32,
                    ],
                );
                gpu::set_mat3(gl, program, "uTurn", letter.place.axes);
                gpu::set_vec3(gl, program, "uMove", letter.place.to);
                gpu::set_vec3(gl, program, "uEye", letter.place.inside([0.0, 0.0, DISTANCE]));
                gpu::set_vec3(gl, program, "uFace", inks.face(letter.face));
                gpu::set_vec3(gl, program, "uSide", inks.side(letter.side));
                for (name, value) in [
                    ("uDepth", letter.depth),
                    ("uBlur", letter.blur),
                    ("uOutline", letter.outline),
                    ("uAlpha", letter.alpha),
                    ("uLight", letter.light),
                    ("uFlash", letter.flash),
                ] {
                    gpu::set_f32(gl, program, name, value);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, 36);
            }
        }
    }

    unsafe fn draw_over(
        &self,
        gl: &glow::Context,
        screen: glow::Framebuffer,
        t: f64,
        texted: bool,
        inks: &Inks,
    ) {
        let effect = self.stage.effect(t);
        let program = &self.over;
        let aspect = self.width as f32 / self.height as f32;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(screen));
            gl.viewport(0, 0, self.width, self.height);
            gl.use_program(Some(program.program));
            gpu::bind_texture(gl, program, "uScene", 0, self.scene.texture);
            gpu::bind_texture(gl, program, "uWords", 1, self.words.texture);
            gpu::bind_texture(gl, program, "uHalo", 2, self.halo[1].texture);
            gpu::set_vec2(gl, program, "uScreen", self.width as f32, self.height as f32);
            gpu::set_f32(gl, program, "uTexted", f32::from(u8::from(texted)));
            gpu::set_f32(gl, program, "uDim", effect.dim);
            gpu::set_f32(gl, program, "uWide", effect.wide);
            gpu::set_f32(gl, program, "uPunch", effect.punch);
            gpu::set_vec2(
                gl,
                program,
                "uShake",
                -0.2 * effect.shake[0] / aspect,
                -0.2 * effect.shake[1],
            );
            let rings = effect.rings.map(|[x, y, wide, strong]| {
                [x / aspect / 2.0 + 0.5, y / 2.0 + 0.5, wide / 2.0, strong]
            });
            gpu::set_vec4s(gl, program, "uRings", &rings);
            gpu::set_vec3(gl, program, "uHot", inks.hot);
            gpu::set_f32(gl, program, "uPlayed", (t / self.seconds).clamp(0.0, 1.0) as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    pub fn delete(self, gl: &glow::Context) {
        unsafe {
            gl.delete_texture(self.field);
            gl.delete_vertex_array(self.vao);
            for program in [&self.letter, &self.copy, &self.blur, &self.over] {
                gl.delete_program(program.program);
            }
            for picture in [&self.scene, &self.words]
                .into_iter()
                .chain(&self.halo)
                .chain(self.moving.iter().flatten())
            {
                picture.delete(gl);
            }
        }
    }
}

/// How far a letter's middle is from the camera.
fn far(letter: &Drawn) -> f32 {
    let [x, y, z] = letter.place.point([0.35, 0.36, -letter.depth / 2.0]);
    (x * x + y * y + (DISTANCE - z) * (DISTANCE - z)).sqrt()
}

/// The frame's inks: the cover's colors, made to read as words.
struct Inks {
    hot: [f32; 3],
    accent: [f32; 3],
    second: [f32; 3],
    deep: [f32; 3],
}

impl Inks {
    fn new(hot: [f32; 3], accent: [f32; 3], second: [f32; 3], deep: [f32; 3]) -> Self {
        Self {
            hot,
            accent,
            second,
            deep,
        }
    }

    /// A face: bright enough to read over the dimmed scene, whatever the
    /// cover (more light of the same color, never washed toward white).
    fn face(&self, ink: Ink) -> [f32; 3] {
        let color = self.ink(ink);
        let most = color.into_iter().fold(0.05, f32::max);
        color.map(|value| value / most * most.max(0.95))
    }

    fn side(&self, ink: Ink) -> [f32; 3] {
        match ink {
            // The deep shade alone is near black: lifted, so the solid shows.
            Ink::Deep => [0, 1, 2].map(|i| self.deep[i] * 1.6 + self.accent[i] * 0.12),
            _ => self.ink(ink),
        }
    }

    fn ink(&self, ink: Ink) -> [f32; 3] {
        match ink {
            Ink::Hot => self.hot,
            Ink::Accent => self.accent,
            Ink::Second => self.second,
            Ink::Deep => self.deep,
        }
    }
}

/// Where each letter's field goes in one picture: rows of letters, the
/// tallest first. Returns the picture's height too.
fn pack(letters: &Letters) -> (Vec<[usize; 2]>, usize) {
    let mut order: Vec<usize> = (0..letters.all.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(letters.all[*at].size[1]));
    let mut cells = vec![[0, 0]; letters.all.len()];
    let (mut x, mut y, mut row) = (0, 0, 0);
    for at in order {
        let [width, height] = letters.all[at].size;
        if x + width > FIELD_WIDTH {
            x = 0;
            y += row + GUTTER;
            row = 0;
        }
        cells[at] = [x, y];
        x += width + GUTTER;
        row = row.max(height);
    }
    (cells, (y + row).max(1))
}

unsafe fn upload_fields(
    gl: &glow::Context,
    letters: &Letters,
    cells: &[[usize; 2]],
    height: usize,
) -> Result<glow::Texture, String> {
    // Nowhere near a letter, where nothing is written.
    let mut all = vec![1.0f32; FIELD_WIDTH * height];
    for (letter, [x, y]) in letters.all.iter().zip(cells) {
        let [width, _] = letter.size;
        for (row, line) in letter.field.chunks_exact(width.max(1)).enumerate() {
            let at = (y + row) * FIELD_WIDTH + x;
            all[at..at + width].copy_from_slice(line);
        }
    }
    let bytes: Vec<u8> = all.iter().flat_map(|value| value.to_ne_bytes()).collect();
    unsafe {
        let field = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(field));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::R16F as i32,
            FIELD_WIDTH as i32,
            height as i32,
            0,
            glow::RED,
            glow::FLOAT,
            glow::PixelUnpackData::Slice(Some(&bytes)),
        );
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        Ok(field)
    }
}
