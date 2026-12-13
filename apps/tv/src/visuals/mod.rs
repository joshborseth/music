//! The now-playing screen's visuals: scenes drawn on the GPU that move with
//! the song, in the cover's color.
//!
//! - `music.rs` hears the TV's output and follows the server's analysis of
//!   the song (beats, bars, sections, drops).
//! - `director.rs` picks the scene for each part of the song.
//! - `gpu.rs` draws it with OpenGL ES, under the app's UI, every frame the
//!   screen shows. The scenes themselves are shaders in `shaders/`, which
//!   also run in the browser lab (`apps/tv/visuals-lab`). `motion.rs` works
//!   out once a frame what they would otherwise work out at every pixel,
//!   and `sizing.rs` picks each scene's size so frames come on time.
//! - `montage.rs` cuts the song's own pictures (its music video's key
//!   frames, from the server) to the beat, for the Montage scene.
//!
//! Everything here runs on the UI thread, inside Slint's rendering
//! notifier. While the visuals show, each frame asks for the next.

/// The bench the server can ask for: each scene alone, timed on the TV.
mod bench;
mod coral;
mod cues;
mod diorama;
mod director;
/// The screen's refresh rate, and what Android says of each frame.
mod display;
/// The film player: plays a song's film from the server in place of the
/// scenes (not the film renderer, which is `offline`).
mod film;
mod gpu;
mod look;
mod montage;
mod motion;
mod music;
mod orrery;
mod particles;
mod scenes;
mod sims;
mod sizing;
mod swarm;
mod transition;

#[cfg(test)]
mod lab;
/// The film renderer, `music-film` (host only, `--features film`).
#[cfg(feature = "film")]
pub mod offline;
#[cfg(test)]
mod sync;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, GraphicsAPI, RenderingState};

pub use diorama::Depth;
pub use film::{Fetch, FilmFrames, FilmIndex, FilmSource, Merged};
pub use look::Cover;
pub use montage::MontageAtlas;

use crate::App;
use crate::catalog::Analysis;
use crate::view::PlayClock;
use bench::{Bench, Step};
use director::{Director, Shot, Showing};
use film::FilmShow;
use gpu::{BenchDraw, FilmLook, Renderer, Shade};
use music::{Listener, Song};

/// Seconds the visuals take to fade in.
const FADE_IN: f32 = 1.2;
/// Seconds the shade takes to move when the lyrics come or go, as the UI's
/// layers did (`animate opacity { duration: 700ms; }`).
const SHADE_MOVE: f32 = 0.7;
/// How often to tell the server how smoothly frames come.
const PACE_REPORT_EVERY: Duration = Duration::from_secs(300);
/// The first report comes this soon, once the scenes have settled on a size.
const FIRST_PACE_REPORT: Duration = Duration::from_secs(20);
/// The server hears of changes of scene at most this often...
const SCENE_REPORT_EVERY: Duration = Duration::from_secs(1);
/// ...and this many wait their turn at most.
const SCENE_REPORTS_WAITING: usize = 8;

/// What the now-playing screen shows, for the visuals.
#[derive(Clone)]
pub struct Stage {
    pub entry_id: String,
    pub cover: Option<Arc<Cover>>,
    /// The cover's depth, for Diorama, once it has arrived.
    pub depth: Option<Arc<Depth>>,
    pub analysis: Option<Arc<Analysis>>,
    /// The song's own pictures (`montage.rs`), once loaded.
    pub montage: Option<Arc<MontageAtlas>>,
    /// The song's film (`film.rs`), once the server has said where it is:
    /// it shows in place of the scenes when it can.
    pub film: Option<Arc<FilmSource>>,
    pub playing: bool,
    /// Cinema subtitles are showing along the bottom.
    pub subtitles: bool,
    /// Full lyrics are showing in the center.
    pub full_lyrics: bool,
}

/// A frame read back from the screen: RGBA, top row first.
pub struct Screenshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

type Capture = Box<dyn FnOnce(Screenshot)>;

struct State {
    stage: Option<Stage>,
    clock: PlayClock,
    listener: Listener,
    director: Director,
    gl: Option<glow::Context>,
    renderer: Option<Renderer>,
    /// Each scene's size, kept through a new GL context and, in `sizes_file`,
    /// to the next time the app starts (`sizing::remember`).
    sizes: String,
    sizes_file: Option<std::path::PathBuf>,
    /// Set when the GPU path could not start: the screen keeps its backdrop.
    failed: bool,
    report: Box<dyn Fn(log::Level, String)>,
    last_frame: Option<Instant>,
    fade: f32,
    song: Option<String>,
    capture: Option<Capture>,
    shade: Shade,
    pace: Pace,
    /// When our part of the frame ended, for timing the UI's after it.
    ui_from: Option<Instant>,
    scene_reports: SceneReports,
    shown_scene: Option<usize>,
    /// GL errors already sent to the server's log, so each goes once.
    errors_reported: Vec<(&'static str, u32)>,
    /// The song's film, when it shows (`film.rs`).
    film: FilmShow,
    /// The screen's refresh rate and frame times (`display.rs`).
    timing: display::Timing,
    /// The bench the server asked for, with the seconds a step, until the
    /// next frame starts it; then the bench under way (`bench.rs`).
    bench_wanted: Option<f32>,
    bench: Option<Bench>,
}

/// The longest a frame takes, in refreshes, to fall in each of
/// `Pace::spans`: on time, slow (no frame dropped, but the GPU or CPU needs
/// more than a refresh: a steady 50 fps on a 60 Hz screen lands here), one
/// frame dropped, more.
const SPANS: [f32; 3] = [1.05, sizing::LATE_REFRESHES, 2.5];

/// How smoothly frames come, between two reports to the server.
#[derive(Default)]
struct Pace {
    since: Option<Instant>,
    frames: u32,
    /// Frames that took longer than a refresh and a half: a stutter.
    late: u32,
    worst: f32,
    reports: u32,
    /// Frames by how long they took (`SPANS`, then longer).
    spans: [u32; 4],
    /// Seconds between frames, summed: the frame time on average.
    seconds: f64,
    /// CPU seconds inside our part of each frame (`State::draw`: the
    /// director, uploads, every GL call of the visuals), summed, and the
    /// most one frame took. The GPU runs behind; this is only its orders.
    ours: f64,
    ours_worst: f32,
    /// CPU seconds Slint's UI took after us (Skia issuing the words and
    /// controls), summed, and over how many frames.
    ui: f64,
    ui_frames: u32,
    /// The same for frames of the film alone.
    ui_film: f64,
    ui_film_frames: u32,
    /// Whether the frame counted last showed the film alone.
    film_now: bool,
    /// Frames with subtitles, and with the full lyrics, over the picture:
    /// the UI's words cost the GPU too.
    subtitles: u32,
    full_lyrics: u32,
    /// The song's film's frames as the screen showed them (`film.rs`).
    film: FilmFrames,
    /// Frames of the film alone (no live scene under it), and those of
    /// them that came on time, for the film's own share of the frames.
    film_alone: u32,
    film_on_time: u32,
}

impl Pace {
    /// Add what the screen showed of the film since the last call.
    fn film(&mut self, frames: FilmFrames) {
        self.film.shown += frames.shown;
        self.film.dropped += frames.dropped;
        self.film.repeated += frames.repeated;
        self.film.missed += frames.missed;
    }

    /// Slint's UI took `seconds` on the CPU after our part of a frame.
    fn ui(&mut self, seconds: f32) {
        self.ui += f64::from(seconds);
        self.ui_frames += 1;
        if self.film_now {
            self.ui_film += f64::from(seconds);
            self.ui_film_frames += 1;
        }
    }

    /// The words over this frame's picture.
    fn words(&mut self, shade: Shade) {
        if shade.subtitles > 0.0 {
            self.subtitles += 1;
        }
        if shade.full_lyrics > 0.0 {
            self.full_lyrics += 1;
        }
    }

    /// Count a frame that took `dt` seconds, `ours` of them in our part on
    /// the CPU, at `now`, on a screen refreshing every `period` seconds;
    /// `film_alone`: the film showed with no live scene under it. Returns a
    /// line for the server when one is due.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        now: Instant,
        dt: f32,
        ours: f32,
        period: f32,
        film_alone: bool,
        size: (u32, u32),
        sizes: impl FnOnce() -> String,
    ) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        self.frames += 1;
        self.film_now = film_alone;
        let refreshes = dt / period;
        if refreshes > sizing::LATE_REFRESHES {
            self.late += 1;
        }
        self.worst = self.worst.max(dt);
        let span = SPANS
            .iter()
            .take_while(|longest| refreshes > **longest)
            .count();
        self.spans[span] += 1;
        if film_alone {
            self.film_alone += 1;
            if span == 0 {
                self.film_on_time += 1;
            }
        }
        self.seconds += f64::from(dt);
        self.ours += f64::from(ours);
        self.ours_worst = self.ours_worst.max(ours);
        let due = if self.reports == 0 {
            FIRST_PACE_REPORT
        } else {
            PACE_REPORT_EVERY
        };
        let elapsed = now - since;
        if elapsed < due {
            return None;
        }
        let frames = f64::from(self.frames.max(1));
        let share = |count: u32| f64::from(count) * 100.0 / frames;
        let ms = |seconds: f64| seconds * 1000.0;
        let frame = self.seconds / frames;
        let ours = self.ours / frames;
        let ui = self.ui / f64::from(self.ui_frames.max(1));
        // What the CPU didn't spend on us or the UI: mostly waiting for the
        // GPU to free a buffer (the swap), so a GPU-bound TV shows it here.
        let waiting = (frame - ours - ui).max(0.0);
        let [on_time, slow, dropped, more] = self.spans;
        let mut line = format!(
            "visuals: {}×{} screen, {:.1} fps, {:.1}% of frames late, worst {:.0} ms; \
             frames {:.0}% on time, {:.0}% slow, {:.0}% one dropped, {:.0}% more; \
             CPU a frame {:.1} ms: visuals {:.1} (worst {:.0}), UI {:.1}, waiting {:.1}; \
             scenes at {}",
            size.0,
            size.1,
            frames / elapsed.as_secs_f64(),
            share(self.late),
            self.worst * 1000.0,
            share(on_time),
            share(slow),
            share(dropped),
            share(more),
            ms(frame),
            ms(ours),
            self.ours_worst * 1000.0,
            ms(ui),
            ms(waiting),
            sizes(),
        );
        if self.ui_film_frames > 0 {
            line.push_str(&format!(
                "; UI with the film alone {:.1} ms",
                ms(self.ui_film / f64::from(self.ui_film_frames))
            ));
        }
        if self.subtitles + self.full_lyrics > 0 {
            line.push_str(&format!(
                "; subtitles over {:.0}% of frames, full lyrics {:.0}%",
                share(self.subtitles),
                share(self.full_lyrics)
            ));
        }
        let film = self.film;
        if film.shown > 0 {
            line.push_str(&format!(
                "; film {} frames shown, {} dropped, {} repeated, {} refreshes missed; \
                 the film alone {:.0}% of frames, {:.0}% of those on time",
                film.shown,
                film.dropped,
                film.repeated,
                film.missed,
                share(self.film_alone),
                f64::from(self.film_on_time) * 100.0 / f64::from(self.film_alone.max(1)),
            ));
        }
        *self = Self {
            reports: self.reports + 1,
            since: Some(now),
            ..Self::default()
        };
        Some(line)
    }

    /// The visuals stopped: the next frames start a fresh count.
    fn pause(&mut self) {
        *self = Self {
            reports: self.reports,
            ..Self::default()
        };
    }
}

/// Each change of scene, for the server's log, so a TV's visuals can be
/// followed from afar: a line a change, at most a line a second. Changes
/// that come quicker wait their turn (each line says the song's seconds),
/// a few at most; the line after any left out says how many were.
#[derive(Default)]
struct SceneReports {
    last: Option<Instant>,
    waiting: VecDeque<String>,
    left_out: u32,
}

impl SceneReports {
    /// The director changed the scene: `line` says how. Returns the line
    /// to send now, if one may go.
    fn change(&mut self, line: String, now: Instant) -> Option<String> {
        if self.waiting.len() < SCENE_REPORTS_WAITING {
            self.waiting.push_back(line);
        } else {
            self.left_out += 1;
        }
        self.due(now)
    }

    /// The next line waiting, once a second has passed since the last.
    fn due(&mut self, now: Instant) -> Option<String> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < SCENE_REPORT_EVERY)
        {
            return None;
        }
        let mut line = self.waiting.pop_front()?;
        if self.left_out > 0 && self.waiting.is_empty() {
            line.push_str(&format!(
                " ({} more change{} left out)",
                self.left_out,
                if self.left_out == 1 { "" } else { "s" }
            ));
            self.left_out = 0;
        }
        self.last = Some(now);
        Some(line)
    }
}

/// The line the server's log gets for a change of scene.
fn scene_line(change: director::Change, seconds: Option<f64>) -> String {
    let at = seconds.map_or("before the song's clock".to_owned(), |seconds| {
        format!("at {seconds:.1} s")
    });
    format!(
        "visuals: scene {} by {:?} ({}) {at}",
        director::SCENES[change.scene].name,
        change.kind,
        change.reason.label(),
    )
}

/// The running visuals. Cheap to clone.
#[derive(Clone)]
pub struct Visuals {
    state: Rc<RefCell<State>>,
}

impl Visuals {
    /// Hook into `app`'s rendering. `report` sends a line to the server's
    /// log at a level: the GPU found and how fast frames come (information),
    /// shaders that failed to compile (a warning), no visuals (an error).
    pub fn install(
        app: &App,
        clock: PlayClock,
        sizes_file: Option<std::path::PathBuf>,
        report: impl Fn(log::Level, String) + 'static,
    ) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |elapsed| {
                elapsed.subsec_nanos() ^ elapsed.as_secs() as u32
            });
        let state = Rc::new(RefCell::new(State {
            stage: None,
            clock,
            listener: Listener::new(),
            director: Director::new(seed),
            gl: None,
            renderer: None,
            sizes: sizes_file
                .as_ref()
                .and_then(|file| std::fs::read_to_string(file).ok())
                .unwrap_or_default(),
            sizes_file,
            failed: false,
            report: Box::new(report),
            last_frame: None,
            fade: 0.0,
            song: None,
            capture: None,
            shade: Shade::default(),
            pace: Pace::default(),
            ui_from: None,
            scene_reports: SceneReports::default(),
            shown_scene: None,
            errors_reported: Vec::new(),
            film: FilmShow::default(),
            timing: display::Timing::default(),
            bench_wanted: None,
            bench: None,
        }));
        let notified = state.clone();
        let window = app.as_weak();
        let hooked = app.window().set_rendering_notifier(move |rendering, api| {
            let Ok(mut state) = notified.try_borrow_mut() else {
                return;
            };
            match rendering {
                RenderingState::RenderingSetup => state.set_up(api),
                RenderingState::BeforeRendering => {
                    let size = window.upgrade().map(|app| app.window().size());
                    if let Some(size) = size
                        && state.draw((size.width, size.height))
                        && let Some(app) = window.upgrade()
                    {
                        app.window().request_redraw();
                    }
                }
                RenderingState::AfterRendering => {
                    if let Some(from) = state.ui_from.take() {
                        state.pace.ui(from.elapsed().as_secs_f32());
                        state.timing.flushed();
                    }
                    if let (Some(capture), Some(gl), Some(app)) =
                        (state.capture.take(), state.gl.as_ref(), window.upgrade())
                    {
                        let size = app.window().size();
                        capture(Screenshot {
                            width: size.width,
                            height: size.height,
                            rgba: Renderer::read_screen(gl, (size.width, size.height)),
                        });
                    }
                }
                RenderingState::RenderingTeardown => state.tear_down(),
                _ => {}
            }
        });
        if let Err(error) = hooked {
            log::warn!("visuals: no GPU hook ({error:?}); showing the backdrop");
            state.borrow_mut().failed = true;
        }
        Self { state }
    }

    /// Show the visuals for `stage`, or stop them (`None`).
    pub fn set_stage(&self, app: &App, stage: Option<Stage>) {
        let Ok(mut state) = self.state.try_borrow_mut() else {
            return;
        };
        let starting = state.stage.is_none() && stage.is_some();
        if stage.is_none() {
            let State { film, gl, .. } = &mut *state;
            film.stop(gl.as_ref());
            state.bench_wanted = None;
            if state.bench.take().is_some() {
                if let Some(renderer) = &mut state.renderer {
                    renderer.set_bench(None);
                }
                let line = "visuals bench: stopped, as the visuals stopped".to_owned();
                log::info!("{line}");
                (state.report)(log::Level::Info, line);
            }
            state.fade = 0.0;
            state.last_frame = None;
            state.pace.pause();
        }
        state.stage = stage;
        if starting {
            app.window().request_redraw();
        }
    }

    /// True when the GPU draws the screen's background, so the UI must
    /// leave it clear.
    pub fn drawing(&self) -> bool {
        // Before the first frame sets the GPU up, assume it will work.
        self.state.try_borrow().is_ok_and(|state| {
            !state.failed
                && state.stage.is_some()
                && (state.renderer.is_some() || state.gl.is_none())
        })
    }

    /// Read the next frame from the screen, with the UI on it.
    pub fn capture(&self, app: &App, done: impl FnOnce(Screenshot) + 'static) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.capture = Some(Box::new(done));
        }
        app.window().request_redraw();
    }

    /// Run the bench (`bench.rs`), measuring each step for `seconds`, from
    /// the next frame, if the visuals show; it reports to the server as it
    /// goes. Only ever when the server asked: it takes over the screen for
    /// a minute or two.
    pub fn bench(&self, seconds: f32) {
        if let Ok(mut state) = self.state.try_borrow_mut()
            && state.stage.is_some()
            && state.bench.is_none()
        {
            state.bench_wanted = Some(seconds);
        }
    }

    /// Move on to the next scene now: for screenshots.
    #[cfg(feature = "screenshots")]
    pub fn skip(&self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.director.skip();
        }
    }
}

/// Keep each scene's size for the next time the app starts, off the UI
/// thread: a write to the TV's flash can take a frame or more.
fn save_sizes(file: Option<&std::path::PathBuf>, sizes: &str) {
    let Some(file) = file.cloned() else {
        return;
    };
    let sizes = sizes.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = std::fs::write(&file, sizes) {
            log::warn!("visuals: could not keep the scenes' sizes: {error}");
        }
    });
}

impl State {
    fn set_up(&mut self, api: &GraphicsAPI<'_>) {
        // A new context (the app came back): nothing from the old one is
        // valid. Drop it without GL calls, since its names could now belong
        // to Skia's objects in the new context.
        self.film.stop(None);
        self.timing.tear_down();
        if let Some(renderer) = self.renderer.take() {
            self.sizes = renderer.remembered_sizes();
        }
        self.gl = None;
        self.failed = false;
        let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
            self.failed = true;
            (self.report)(
                log::Level::Error,
                "visuals: the UI is not drawn with OpenGL; no visuals".to_owned(),
            );
            return;
        };
        let gl = unsafe { glow::Context::from_loader_function_cstr(|name| get_proc_address(name)) };
        match Renderer::new(&gl) {
            Ok((renderer, report)) => {
                let mut line = format!("visuals: GPU {} ({})", report.renderer, report.version);
                let level = if report.errors.is_empty() {
                    log::Level::Info
                } else {
                    line.push_str(&format!("; scenes left out: {}", report.errors.join(" | ")));
                    log::Level::Warn
                };
                log::log!(level, "{line}");
                (self.report)(level, line);
                let mut renderer = renderer;
                renderer.resume_sizes(&self.sizes);
                self.renderer = Some(renderer);
                let line = self.timing.set_up();
                log::info!("{line}");
                (self.report)(log::Level::Info, line);
            }
            Err(report) => {
                let line = format!(
                    "visuals: could not start on {} ({}): {}",
                    report.renderer,
                    report.version,
                    report.errors.join(" | ")
                );
                log::error!("{line}");
                (self.report)(log::Level::Error, line);
                self.failed = true;
            }
        }
        self.gl = Some(gl);
    }

    fn tear_down(&mut self) {
        self.timing.tear_down();
        self.film.stop(self.gl.as_ref());
        if let (Some(renderer), Some(gl)) = (self.renderer.take(), self.gl.as_ref()) {
            self.sizes = renderer.remembered_sizes();
            renderer.delete(gl);
        }
        self.gl = None;
    }

    /// Draw a frame if the visuals show. True when another frame is wanted.
    fn draw(&mut self, size: (u32, u32)) -> bool {
        if self.failed {
            return false;
        }
        let Some(stage) = self.stage.clone() else {
            return false;
        };
        let (Some(gl), Some(renderer)) = (self.gl.as_ref(), self.renderer.as_mut()) else {
            return false;
        };
        let now = Instant::now();
        self.timing.begin();
        let refresh = self.timing.refresh();
        // The song's timeline is read as far ahead as a frame takes to
        // reach the screen, where the compositor says how long that is.
        if let Some(latency) = self.timing.latency() {
            self.listener.set_show_ahead(latency);
        }
        // How long the last frame really took; `None` on the first.
        let took = self.last_frame.map(|last| (now - last).as_secs_f32());
        let dt = took.unwrap_or(refresh.seconds()).clamp(0.001, 0.1);
        self.last_frame = Some(now);
        self.fade = (self.fade + dt / FADE_IN).min(1.0);
        // Only frames of the scenes alone size them, not the film's.
        if took.is_some() && self.film.mix() == 0.0 {
            if renderer.pace(dt, refresh.seconds()) {
                self.sizes = renderer.remembered_sizes();
                save_sizes(self.sizes_file.as_ref(), &self.sizes);
            }
        }

        if self.song.as_deref() != Some(stage.entry_id.as_str()) {
            self.song = Some(stage.entry_id.clone());
            self.listener.new_song();
        }
        renderer.set_cover(gl, stage.cover.as_ref());
        renderer.set_depth(gl, stage.depth.as_ref());
        renderer.set_montage(gl, stage.montage.as_ref());
        // The clock already counts what is heard.
        let seconds = self
            .clock
            .seconds()
            .filter(|(entry, _)| *entry == stage.entry_id)
            .map(|(_, seconds)| seconds);
        let step = dt / SHADE_MOVE;
        let toward = |value: f32, on: bool| {
            if on {
                (value + step).min(1.0)
            } else {
                (value - step).max(0.0)
            }
        };
        self.shade = Shade {
            top: toward(self.shade.top, true),
            subtitles: toward(self.shade.subtitles, stage.subtitles),
            full_lyrics: toward(self.shade.full_lyrics, stage.full_lyrics),
        };
        let song = stage
            .analysis
            .as_deref()
            .zip(seconds)
            .map(|(analysis, seconds)| Song {
                analysis,
                seconds,
                playing: stage.playing,
            });
        let music = self.listener.hear(dt, song);

        // The bench, when the server asked for one: it draws instead.
        let fresh = if let Some(seconds) = self.bench_wanted.take() {
            let bench = Bench::new(seconds, |scene| renderer.can_draw(scene));
            let left_out: Vec<&str> = (0..director::SCENES.len())
                .filter(|scene| !renderer.can_draw(*scene))
                .map(|scene| director::SCENES[scene].name)
                .collect();
            let line = bench.start_line(&left_out);
            log::info!("{line}");
            (self.report)(log::Level::Info, line);
            self.film.stop(Some(gl));
            self.pace.pause();
            self.bench = Some(bench);
            true
        } else {
            false
        };
        if let Some(bench) = &mut self.bench {
            let tick = bench.frame(took.filter(|_| !fresh), refresh.seconds());
            if tick.measuring_from_now {
                self.timing.bench_start();
            }
            if let Some(mut line) = tick.ended {
                if let Some(screen) = self.timing.bench_take() {
                    line.push_str("; ");
                    line.push_str(&screen);
                }
                log::info!("{line}");
                (self.report)(log::Level::Info, line);
            }
            match tick.step {
                Some(step) => {
                    if step != (Step::Split { discarded: false }) {
                        renderer.discard_screen(gl);
                    }
                    match step {
                        Step::Present => renderer.bench_present(gl, size, false),
                        Step::Split { .. } => renderer.bench_present(gl, size, true),
                        Step::Passes { scene } | Step::Scene { scene, .. } => {
                            renderer.set_bench(step.size().map(|size| BenchDraw {
                                size,
                                scenes: matches!(step, Step::Scene { .. }),
                            }));
                            let shot = Shot {
                                current: Showing {
                                    scene,
                                    seed: 0.37,
                                    age: 10.0,
                                },
                                next: None,
                                kind: crate::catalog::TransitionKind::Cut,
                            };
                            renderer.release_unused(&shot);
                            renderer.draw(
                                gl,
                                &music,
                                &mut self.listener,
                                &shot,
                                self.fade,
                                self.shade,
                                size,
                            );
                        }
                    }
                    renderer.cover_screen(gl);
                    self.ui_from = Some(Instant::now());
                    return true;
                }
                None => {
                    let line = bench.done_line();
                    log::info!("{line}");
                    (self.report)(log::Level::Info, line);
                    self.bench = None;
                    renderer.set_bench(None);
                    self.pace.pause();
                }
            }
        }

        // Everything below covers the whole screen, so what Skia cleared it
        // to so far can go (`discard_screen`).
        renderer.discard_screen(gl);
        // The song's film, when it shows: over the scenes while one gives
        // way to the other, alone once it is in.
        let mut film_lines = Vec::new();
        let plan = self.film.update(
            gl,
            renderer.can_draw_film(),
            &stage.entry_id,
            stage.film.as_ref(),
            seconds,
            stage.playing,
            (music.on_beat, music.on_downbeat),
            dt,
            refresh.period,
            self.listener.show_ahead(),
            &mut film_lines,
        );
        for (level, line) in film_lines {
            log::log!(level, "{line}");
            (self.report)(level, line);
        }
        // The director goes on under the film, so the scenes pick up where
        // the song is when they come back; its changes aren't seen then.
        self.director
            .set_available(std::array::from_fn(|scene| renderer.can_draw(scene)));
        let mut shot: Shot = self.director.direct(&music, Some(stage.entry_id.as_str()));
        let scene_report = match self.director.take_change() {
            Some(_) if !plan.live() => None,
            Some(change) => self.scene_reports.change(scene_line(change, seconds), now),
            None => self.scene_reports.due(now),
        };
        if let Some(line) = scene_report {
            log::info!("{line}");
            (self.report)(log::Level::Info, line);
        }
        // The director picks only scenes the renderer can draw, and moves
        // on from one that stops being drawable, but the one leaving may
        // not be drawable either: it keeps its frozen last frame, which
        // needs nothing (Diorama loses its depth the moment a new song
        // starts, as it melts away). One never drawn shows another.
        let frozen = shot.next.is_some() && renderer.holds_frame(shot.current.scene);
        if !renderer.can_draw(shot.current.scene) && !frozen {
            shot.current.scene = (0..director::SCENES.len())
                .find(|scene| renderer.can_draw(*scene))
                .unwrap_or(0);
        }
        if shot.next.is_some_and(|(next, _)| {
            !renderer.can_draw(next.scene) || next.scene == shot.current.scene
        }) {
            shot.next = None;
        }
        let latest = shot.next.map_or(shot.current.scene, |(next, _)| next.scene);
        if plan.live() && self.shown_scene != Some(latest) {
            self.shown_scene = Some(latest);
            log::info!(
                "visuals: {} ({:?})",
                director::SCENES[latest].name,
                music.section.map(|section| section.kind)
            );
        }
        let before = gl_errors(gl);
        // The film's newest frame first: see `film_latch`.
        let latched = renderer.film_latch(gl, self.film.current());
        // Mark the GPU's way through the frame here (`display.rs`): the
        // texture update has just flushed, or nothing is drawn yet, so the
        // flush costs nothing.
        self.timing.mark(|| unsafe { glow::HasContext::flush(gl) });
        self.timing.film_alone(!plan.live());
        if plan.live() {
            renderer.release_unused(&shot);
            renderer.draw(
                gl,
                &music,
                &mut self.listener,
                &shot,
                self.fade,
                self.shade,
                size,
            );
        }
        let look = plan.picture.map(|picture| FilmLook {
            picture,
            mix: plan.mix,
            fade: self.fade,
            shade: self.shade,
            width: size.0,
            height: size.1,
        });
        let (current, leaving) = self.film.players();
        renderer.film_frame(gl, current, leaving, look);
        self.film.latched(
            latched,
            look.is_some_and(|look| look.picture == film::Picture::Current),
            stage.playing,
        );
        self.pace.film(self.film.take_frames());
        renderer.cover_screen(gl);
        let after = gl_errors(gl);
        for (when, codes) in [("before the visuals", before), ("in the visuals", after)] {
            for code in codes {
                if !self.errors_reported.contains(&(when, code)) {
                    self.errors_reported.push((when, code));
                    let line = format!("visuals: GL error {code:#06x} {when}");
                    log::error!("{line}");
                    (self.report)(log::Level::Error, line);
                }
            }
        }

        let end = Instant::now();
        self.pace.words(self.shade);
        if let Some(took) = took
            && let Some(line) = self.pace.frame(
                end,
                took,
                (end - now).as_secs_f32(),
                refresh.seconds(),
                !plan.live(),
                size,
                || renderer.sizes(),
            )
        {
            log::info!("{line}");
            (self.report)(log::Level::Info, line);
            if let Some(line) = self.timing.take_line() {
                let line = format!(
                    "visuals: {line}; the song read {:.0} ms ahead",
                    self.listener.show_ahead() * 1000.0
                );
                log::info!("{line}");
                (self.report)(log::Level::Info, line);
            }
        }
        self.ui_from = Some(Instant::now());
        true
    }
}

/// The GL errors waiting to be read, at most a few. `GL_CONTEXT_LOST`
/// (0x0507) means the GPU was reset and nothing draws any more.
fn gl_errors(gl: &glow::Context) -> Vec<u32> {
    use glow::HasContext;
    let mut codes = Vec::new();
    for _ in 0..4 {
        let code = unsafe { gl.get_error() };
        if code == glow::NO_ERROR {
            break;
        }
        codes.push(code);
    }
    codes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_changes_reach_the_server_at_most_once_a_second() {
        let start = Instant::now();
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
        let mut reports = SceneReports::default();
        assert_eq!(reports.change("Halo".into(), at(0.0)), Some("Halo".into()));
        // Two more within the second: each goes a second after the last.
        assert_eq!(reports.change("Swarm".into(), at(0.3)), None);
        assert_eq!(reports.change("Coral".into(), at(0.6)), None);
        assert_eq!(reports.due(at(0.9)), None);
        assert_eq!(reports.due(at(1.0)), Some("Swarm".into()));
        assert_eq!(reports.due(at(1.5)), None);
        assert_eq!(reports.due(at(2.0)), Some("Coral".into()));
        assert_eq!(reports.due(at(5.0)), None);
        // A scene changing every frame: a few wait, the rest are counted.
        for frame in 0..20 {
            reports.change(format!("{frame}"), at(5.0 + frame as f32 / 60.0));
        }
        let sent: Vec<String> = (0..12)
            .filter_map(|second| reports.due(at(6.0 + second as f32)))
            .collect();
        assert_eq!(sent.len(), SCENE_REPORTS_WAITING);
        assert_eq!(sent[0], "1");
        assert_eq!(sent[7], "8 (11 more changes left out)");
        assert_eq!(
            reports.change("Tunnel".into(), at(30.0)),
            Some("Tunnel".into())
        );
    }

    #[test]
    fn the_pace_report_tells_the_films_ui_and_the_words() {
        let start = Instant::now();
        let mut pace = Pace {
            since: Some(start),
            ..Pace::default()
        };
        let mut at = start;
        let mut lines = Vec::new();
        // Half of 20 s the film alone, its UI taking 3 ms, under subtitles.
        for frame in 1..=1200u32 {
            at += Duration::from_nanos(16_666_667);
            let film = frame > 600;
            pace.words(Shade {
                subtitles: if film { 1.0 } else { 0.0 },
                ..Shade::default()
            });
            lines.extend(pace.frame(
                at,
                1.0 / 60.0,
                0.002,
                1.0 / 60.0,
                film,
                (1920, 1080),
                || "none shown yet".into(),
            ));
            pace.ui(if film { 0.003 } else { 0.001 });
        }
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains(
                "UI 2.0, waiting 12.7; scenes at none shown yet; UI with the film alone 3.0 ms; \
                 subtitles over 50% of frames, full lyrics 0%"
            ),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn the_pace_report_says_where_the_time_goes() {
        let start = Instant::now();
        let mut pace = Pace {
            since: Some(start),
            ..Pace::default()
        };
        let mut at = start;
        let mut lines = Vec::new();
        // 20 s of a GPU-bound TV: most frames take 20 ms, none late enough
        // to count; a tenth on time, a fiftieth with one dropped.
        for frame in 1..=1000u32 {
            let ms = match frame % 50 {
                0 => 40,
                1..=5 => 16,
                _ => 20,
            };
            at += Duration::from_millis(ms);
            pace.ui(0.001);
            let dt = ms as f32 / 1000.0;
            lines.extend(
                pace.frame(at, dt, 0.004, 1.0 / 60.0, false, (1920, 1080), || {
                    "Ink 85% (50 fps)".into()
                }),
            );
        }
        assert_eq!(
            lines,
            [
                "visuals: 1920×1080 screen, 50.0 fps, 2.0% of frames late, worst 40 ms; \
                 frames 10% on time, 88% slow, 2% one dropped, 0% more; \
                 CPU a frame 20.0 ms: visuals 4.0 (worst 4), UI 1.0, waiting 15.0; \
                 scenes at Ink 85% (50 fps)"
            ]
        );
        // It starts over, and the next comes five minutes on.
        assert_eq!(pace.frames, 0);
        assert_eq!(pace.reports, 1);
    }

    #[test]
    fn a_scene_change_line_says_what_why_and_when() {
        let change = director::Change {
            scene: 0,
            kind: crate::catalog::TransitionKind::Wipe,
            reason: director::Reason::Section,
        };
        assert_eq!(
            scene_line(change, Some(21.96)),
            format!(
                "visuals: scene {} by Wipe (section) at 22.0 s",
                director::SCENES[0].name
            )
        );
    }
}
