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

mod coral;
mod cues;
mod diorama;
mod director;
mod film;
mod gpu;
mod look;
mod montage;
mod motion;
mod music;
mod particles;
mod sims;
mod sizing;
mod swarm;
mod transition;

#[cfg(test)]
mod lab;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, GraphicsAPI, RenderingState};

pub use diorama::Depth;
pub use film::{Fetch, FilmSource};
pub use look::Cover;
pub use montage::MontageAtlas;

use crate::App;
use crate::catalog::Analysis;
use crate::view::PlayClock;
use director::{Director, Shot};
use film::Player;
use gpu::{Renderer, Shade};
use music::{Listener, Song};

/// Seconds the visuals take to fade in.
const FADE_IN: f32 = 1.2;
/// Seconds the stage film takes to fade in once its first frame shows.
const FILM_FADE_IN: f32 = 0.8;
/// How far ahead of the clock the film's frame is picked: a frame shows a
/// refresh or two after it is drawn (as `music.rs` reads the analysis),
/// and takes a refresh to reach the texture from the decoder.
const FILM_LEAD: f64 = 0.05;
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
    /// The song's concert-stage film (`film.rs`), when the server has
    /// rendered one: it shows in place of the scenes.
    pub film: Option<Arc<FilmSource>>,
    pub playing: bool,
    /// The lyrics show on the right, beside the song.
    pub side: bool,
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
    /// Set when the GPU path could not start: the screen keeps its backdrop.
    failed: bool,
    report: Box<dyn Fn(log::Level, String)>,
    last_frame: Option<Instant>,
    fade: f32,
    song: Option<String>,
    capture: Option<Capture>,
    shade: Shade,
    pace: Pace,
    scene_reports: SceneReports,
    shown_scene: Option<usize>,
    /// GL errors already sent to the server's log, so each goes once.
    errors_reported: Vec<(&'static str, u32)>,
    /// The stage film playing, its fade in, and the film that failed to
    /// play (it isn't tried again for the same song).
    player: Option<Player>,
    film_fade: f32,
    film_failed: Option<String>,
}

/// How smoothly frames come, between two reports to the server.
#[derive(Default)]
struct Pace {
    since: Option<Instant>,
    frames: u32,
    /// Frames that took longer than a frame and a half at 60 Hz: a stutter.
    late: u32,
    worst: f32,
    reports: u32,
}

impl Pace {
    /// Count a frame that took `dt` seconds. Returns a line for the server
    /// when one is due.
    fn frame(
        &mut self,
        dt: f32,
        size: (u32, u32),
        sizes: impl FnOnce() -> String,
    ) -> Option<String> {
        let now = Instant::now();
        let since = *self.since.get_or_insert(now);
        self.frames += 1;
        if dt > sizing::LATE {
            self.late += 1;
        }
        self.worst = self.worst.max(dt);
        let due = if self.reports == 0 {
            FIRST_PACE_REPORT
        } else {
            PACE_REPORT_EVERY
        };
        let elapsed = now - since;
        if elapsed < due {
            return None;
        }
        let line = format!(
            "visuals: {}×{} screen, {:.1} fps, {:.1}% of frames late, worst {:.0} ms; scenes at {}",
            size.0,
            size.1,
            f64::from(self.frames) / elapsed.as_secs_f64(),
            f64::from(self.late) * 100.0 / f64::from(self.frames.max(1)),
            self.worst * 1000.0,
            sizes(),
        );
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
            failed: false,
            report: Box::new(report),
            last_frame: None,
            fade: 0.0,
            song: None,
            capture: None,
            shade: Shade::default(),
            pace: Pace::default(),
            scene_reports: SceneReports::default(),
            shown_scene: None,
            errors_reported: Vec::new(),
            player: None,
            film_fade: 0.0,
            film_failed: None,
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
            state.stop_film();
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

    /// Move on to the next scene now: for screenshots.
    #[cfg(feature = "screenshots")]
    pub fn skip(&self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.director.skip();
        }
    }
}

impl State {
    fn set_up(&mut self, api: &GraphicsAPI<'_>) {
        // A new context (the app came back): nothing from the old one is
        // valid. Drop it without GL calls, since its names could now belong
        // to Skia's objects in the new context.
        self.renderer = None;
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
                self.renderer = Some(renderer);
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
        self.stop_film();
        if let (Some(renderer), Some(gl)) = (self.renderer.take(), self.gl.as_ref()) {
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
        let (Some(_), Some(renderer)) = (self.gl.as_ref(), self.renderer.as_mut()) else {
            return false;
        };
        let now = Instant::now();
        // How long the last frame really took; `None` on the first.
        let took = self.last_frame.map(|last| (now - last).as_secs_f32());
        let dt = took.unwrap_or(1.0 / 60.0).clamp(0.001, 0.1);
        self.last_frame = Some(now);
        self.fade = (self.fade + dt / FADE_IN).min(1.0);
        if took.is_some() {
            renderer.pace(dt);
        }

        if self.song.as_deref() != Some(stage.entry_id.as_str()) {
            self.song = Some(stage.entry_id.clone());
            self.listener.new_song();
        }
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
            side: toward(self.shade.side, stage.side),
            centre: toward(self.shade.centre, !stage.side),
        };
        if self.film(&stage, seconds, dt, size) {
            if let Some(took) = took
                && let Some(renderer) = self.renderer.as_ref()
                && let Some(line) = self.pace.frame(took, size, || {
                    format!("{} (the stage film)", renderer.sizes())
                })
            {
                log::info!("{line}");
                (self.report)(log::Level::Info, line);
            }
            return true;
        }
        let (Some(gl), Some(renderer)) = (self.gl.as_ref(), self.renderer.as_mut()) else {
            return false;
        };
        renderer.set_cover(gl, stage.cover.as_ref());
        renderer.set_depth(gl, stage.depth.as_ref());
        renderer.set_montage(gl, stage.montage.as_ref());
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
        self.director
            .set_available(std::array::from_fn(|scene| renderer.can_draw(scene)));
        let mut shot: Shot = self.director.direct(&music, Some(stage.entry_id.as_str()));
        let scene_report = match self.director.take_change() {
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
        if self.shown_scene != Some(latest) {
            self.shown_scene = Some(latest);
            log::info!(
                "visuals: {} ({:?})",
                director::SCENES[latest].name,
                music.section.map(|section| section.kind)
            );
        }
        renderer.release_unused(&shot);
        let before = gl_errors(gl);
        renderer.draw(
            gl,
            &music,
            &mut self.listener,
            &shot,
            self.fade,
            self.shade,
            size,
        );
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

        if let Some(took) = took
            && let Some(line) = self.pace.frame(took, size, || renderer.sizes())
        {
            log::info!("{line}");
            (self.report)(log::Level::Info, line);
        }
        true
    }
}

impl State {
    /// Show the stage film, if the song has one and it has a frame: true
    /// when it drew the screen. Starts and stops the player as songs come
    /// and go.
    fn film(&mut self, stage: &Stage, seconds: Option<f64>, dt: f32, size: (u32, u32)) -> bool {
        let (Some(_), Some(renderer)) = (self.gl.as_ref(), self.renderer.as_ref()) else {
            return false;
        };
        let wanted = stage
            .film
            .as_ref()
            .filter(|_| renderer.can_draw_film())
            .filter(|source| self.film_failed.as_deref() != Some(source.film.video_id.as_str()));
        if self.player.as_ref().is_some_and(|player| {
            wanted.is_none_or(|source| source.film.video_id != player.video_id())
        }) {
            self.stop_film();
        }
        let Some(source) = wanted else {
            return false;
        };
        let (Some(gl), Some(renderer)) = (self.gl.as_ref(), self.renderer.as_mut()) else {
            return false;
        };
        if self.player.is_none() {
            match Player::start(gl, source) {
                Ok(player) => {
                    let line = format!(
                        "visuals: playing the stage film of {} ({} frames)",
                        source.film.video_id,
                        player.frames()
                    );
                    log::info!("{line}");
                    (self.report)(log::Level::Info, line);
                    self.player = Some(player);
                    self.film_fade = 0.0;
                }
                Err(error) => {
                    let line = format!(
                        "visuals: no stage film for {}: {error}",
                        source.film.video_id
                    );
                    log::warn!("{line}");
                    (self.report)(log::Level::Warn, line);
                    self.film_failed = Some(source.film.video_id.clone());
                    return false;
                }
            }
        }
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        if let Some(error) = player.failure() {
            let line = format!(
                "visuals: the stage film of {} stopped: {error}",
                source.film.video_id
            );
            log::warn!("{line}");
            (self.report)(log::Level::Warn, line);
            self.film_failed = Some(source.film.video_id.clone());
            self.stop_film();
            return false;
        }
        if let Some(seconds) = seconds {
            player.set_target(film::frame_at(
                seconds + FILM_LEAD,
                player.fps(),
                player.frames(),
            ));
        }
        let drawn = renderer.draw_film(gl, player, self.fade * self.film_fade, self.shade, size);
        if drawn {
            self.film_fade = (self.film_fade + dt / FILM_FADE_IN).min(1.0);
        }
        drawn
    }

    fn stop_film(&mut self) {
        if let Some(player) = self.player.take() {
            match self.gl.as_ref() {
                Some(gl) => player.stop(gl),
                None => drop(player),
            }
        }
        self.film_fade = 0.0;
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
    fn a_scene_change_line_says_what_why_and_when() {
        let change = director::Change {
            scene: director::scene_index("Tunnel"),
            kind: crate::catalog::TransitionKind::Wipe,
            reason: director::Reason::Section,
        };
        assert_eq!(
            scene_line(change, Some(21.96)),
            "visuals: scene Tunnel by Wipe (section) at 22.0 s"
        );
    }
}
