//! The film PLAYER: a song's visuals as the server rendered them ahead
//! (`apps/server/src/film/`, made by `offline/`, the film renderer), played
//! on the TV in place of the live scenes, in time with the song.
//!
//! The server sends raw H.264 with no container, and an index of where
//! each frame's bytes start (`TvFilm::offsets`), so the TV needs no
//! demuxer. The film is served while it renders: the index grows, and the
//! UI asks for the new part about once a second (`FilmIndex::merge`). A
//! fetcher thread reads the stream a couple of seconds at a time with byte
//! ranges, only frames the index says are ready, and a decoder thread
//! feeds Android's hardware decoder (`AMediaCodec`, `android.rs`), which
//! draws into a `SurfaceTexture`: the picture reaches the GPU as an
//! external texture without a copy (`film.glsl`).
//!
//! The UI thread says which frame the next refresh shows (`Pacer`: one
//! frame a refresh, counted by `Refreshes` from the frames' start times,
//! against `FilmClock`, the song's clock smoothed through the jumps the
//! play clock makes as it re-anchors; it drops or repeats a frame only when
//! that clock drifts away, or the screen's rate differs from the film's),
//! and hands it over only once this refresh's frame has latched, so the
//! decoder never releases a frame early. The decoder keeps a few frames
//! ahead and releases each one when its turn comes (`Schedule`), so a
//! pause holds the frame and a seek restarts from the keyframe before it.
//! `FilmShow` decides when the film shows (`Takeover`): live scenes first,
//! the film once it is in step at the song's position and far enough
//! ahead of it, and the live scenes again if playback catches the render.
//!
//! Everything but the decoder is here, without Android, so the tests drive
//! it on the host.

// Only Android has a decoder to drive; elsewhere the logic is tested alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::catalog::{FilmStatus, StreamError, TvFilm};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::Player;

/// Reads bytes `start` up to `end` of the stream at `path`. Called on the
/// fetcher thread, so it may block.
pub type Fetch = Arc<dyn Fn(&str, u64, u64) -> Result<Vec<u8>, StreamError> + Send + Sync>;

/// A song's film and how to read it: shared by the UI (which grows the
/// index), the visuals, and the player's threads.
pub struct FilmSource {
    index: Mutex<FilmIndex>,
    pub fetch: Fetch,
}

impl FilmSource {
    pub fn new(index: FilmIndex, fetch: Fetch) -> Self {
        Self {
            index: Mutex::new(index),
            fetch,
        }
    }

    pub fn index(&self) -> MutexGuard<'_, FilmIndex> {
        // A panic while holding it leaves a whole index: no harm reading on.
        self.index
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Frames fed to the decoder ahead of the one showing, so a frame is
/// always decoded before its turn: a fifth of a second at 60 fps.
pub(super) const AHEAD: usize = 12;
/// Frames the fetcher reads in one request: two seconds at 60 fps, about
/// 6 MB at the server's 25 Mbit/s cap. The first read after a seek is one
/// keyframe's worth (`keyframe_every`), so a start waits for less.
pub(super) const BATCH: usize = 120;
/// Frames that wait between the fetcher and the decoder.
pub(super) const WAITING: usize = 2 * BATCH;
/// Times in a row a read of the stream may fail before the film gives up.
pub(super) const FETCH_TRIES: u32 = 5;

/// How far ahead of the song's clock the film's frame is picked, for a
/// screen refreshing every `period` seconds whose frames take `show_ahead`
/// to reach it (what `music.rs` reads the live scenes ahead by): the frame
/// asked for now reaches the texture by the next refresh, and shows
/// `show_ahead` after that is drawn. A film's frame `n` is the song at
/// exactly `n / fps` (`offline/`), so this is the film's whole lead; the
/// frame picked is the nearest, not the one before (`ideal_frame`).
pub(super) fn film_lead(period: f64, show_ahead: f64) -> f64 {
    period + show_ahead
}

/// The film's frame, fractional, for the song's clock at `seconds`, half a
/// frame on, so the `Pacer`'s whole frames round to the nearest.
pub(super) fn ideal_frame(seconds: f64, lead: f64, fps: f64) -> f64 {
    (seconds + lead) * fps + 0.5
}
/// While a film renders, it takes over once this many seconds of it are
/// ready beyond the song's position...
const TAKE_OVER_AHEAD: f64 = 10.0;
/// ...or this many, if the render runs this many times faster than real time.
const FAST_AHEAD: f64 = 4.0;
const FAST_RENDER: f64 = 1.5;
/// It gives way to the live scenes when playback comes this close to the
/// render: the fade out still has frames to show.
const FALL_BACK_AHEAD: f64 = 2.0;
/// The player starts this far ahead of the render's reach, so it is in
/// step by the time the film may show.
const START_AHEAD: f64 = 2.0;
/// Seconds the film takes to fade in or out over the live scenes...
const FILM_FADE: f32 = 0.8;
/// ...and quickly: at a song's start, or when the film lost its step.
const QUICK_FADE: f32 = 0.25;
/// Frames the picture may be from the one due and still count as in step.
const SYNC_SLACK: usize = 3;
/// Seconds a showing film may be out of step (a seek: the decoder catches
/// up from the keyframe) before it gives way to the live scenes. Its last
/// frame holds meanwhile.
const HOLD_UNSYNCED: f32 = 1.0;
/// A take-over waits for a bar to start, at most this long; then a beat...
const BAR_WAIT: f32 = 2.6;
/// ...then goes anyway.
const BEAT_WAIT: f32 = 3.5;
/// A film that can take over within the song's first seconds comes in
/// quickly instead of on a bar.
const SONG_START: f64 = 1.5;
/// At a change of song, the last film's last frame holds this long at most
/// for the next song's film to come up in step; then the live scenes.
const LEAVING_HOLD: f32 = 1.0;
/// A jump of more frames than this is a seek, not a drop.
const SEEK_FRAMES: usize = 30;

/// A song's film index as the TV knows it: the server's answers to
/// `/tv/film`, merged. `offsets[n]` is where frame `n` starts, and
/// `offsets[ready]` where the last ready frame ends.
#[derive(Debug, Clone, PartialEq)]
pub struct FilmIndex {
    pub video_id: String,
    pub engine: String,
    pub render: String,
    pub status: FilmStatus,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub keyframe_every: u32,
    /// How many frames the film will have, once its render has started.
    pub frames: Option<usize>,
    pub render_fps: Option<f64>,
    pub offsets: Vec<u64>,
    pub stream_path: String,
    /// Counts the times the offsets were thrown away (a new render): a
    /// player started on an older one must start over.
    pub generation: u64,
    /// The index must be asked for again from frame 0: the stream answered
    /// 404, or an answer didn't fit what was known.
    pub stale: bool,
}

/// What merging an answer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merged {
    /// New frames (or none) of the same render.
    Grew,
    /// Another render or engine: the index starts over.
    Replaced,
    /// The answer didn't fit: ask again from frame 0.
    Refused,
}

impl FilmIndex {
    /// The index of a first answer, which must start at frame 0.
    pub fn new(film: &TvFilm) -> Option<Self> {
        let mut index = Self {
            video_id: film.video_id.clone(),
            engine: String::new(),
            render: String::new(),
            status: FilmStatus::Queued,
            fps: 0,
            width: 0,
            height: 0,
            keyframe_every: 0,
            frames: None,
            render_fps: None,
            offsets: Vec::new(),
            stream_path: String::new(),
            generation: 0,
            stale: true,
        };
        (index.merge(film) == Merged::Replaced).then_some(index)
    }

    /// Frames in the stream now.
    pub fn ready(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    /// The whole film is in the stream.
    pub fn complete(&self) -> bool {
        self.status == FilmStatus::Ready && self.frames.is_some_and(|frames| self.ready() >= frames)
    }

    /// The frame to ask the server for the index from.
    pub fn ask_from(&self) -> usize {
        if self.stale { 0 } else { self.ready() }
    }

    /// Whether the UI should keep asking the server about this film.
    pub fn wants_more(&self) -> bool {
        self.stale || !self.complete()
    }

    /// Take in an answer to `/tv/film?from=…`.
    pub fn merge(&mut self, film: &TvFilm) -> Merged {
        if film.video_id != self.video_id || !sane(film) {
            self.stale = true;
            return Merged::Refused;
        }
        let from = film.offsets_from as usize;
        let same = film.engine == self.engine && film.render == self.render && !self.stale;
        if !same {
            // Another render (or the first answer): only a whole index will do.
            if from != 0 {
                self.stale = true;
                return Merged::Refused;
            }
            self.engine.clone_from(&film.engine);
            self.render.clone_from(&film.render);
            self.offsets.clear();
            self.generation += 1;
            self.stale = false;
        }
        // The new part starts where a frame known starts, or the end.
        if !film.offsets.is_empty() {
            match self.offsets.get(from) {
                Some(start) if *start == film.offsets[0] => {}
                None if self.offsets.is_empty() && from == 0 => {}
                _ => {
                    self.stale = true;
                    return Merged::Refused;
                }
            }
            self.offsets.truncate(from);
            self.offsets.extend_from_slice(&film.offsets);
        }
        self.status = film.status;
        self.fps = film.fps;
        self.width = film.width;
        self.height = film.height;
        self.keyframe_every = film.keyframe_every;
        self.frames = film.frames.map(|frames| frames as usize);
        self.render_fps = film.render_fps;
        self.stream_path.clone_from(&film.stream_path);
        if same { Merged::Grew } else { Merged::Replaced }
    }

    /// The facts `FilmShow` decides on.
    pub(super) fn view(&self) -> IndexView {
        IndexView {
            status: self.status,
            fps: self.fps,
            ready: self.ready(),
            frames: self.frames,
            render_fps: self.render_fps,
            complete: self.complete(),
            generation: self.generation,
        }
    }
}

/// Numbers a film can play with: the offsets climb, nothing is zero.
fn sane(film: &TvFilm) -> bool {
    film.fps > 0
        && film.fps <= 240
        && film.width > 0
        && film.height > 0
        && film.keyframe_every > 0
        && film.offsets.windows(2).all(|pair| pair[0] <= pair[1])
        && film.frames.is_none_or(|frames| frames >= film.ready_frames)
        && (film.offsets.is_empty()
            || film.offsets_from + film.offsets.len() as u64 == film.ready_frames + 1)
}

/// What `FilmShow` reads from an index each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct IndexView {
    pub status: FilmStatus,
    pub fps: u32,
    pub ready: usize,
    pub frames: Option<usize>,
    pub render_fps: Option<f64>,
    pub complete: bool,
    pub generation: u64,
}

impl IndexView {
    /// Seconds of film ready beyond `frame`.
    fn ahead(&self, frame: usize) -> f64 {
        (self.ready as f64 - frame as f64) / f64::from(self.fps.max(1))
    }

    /// Whether the film may show at `frame`: all of it is there, or enough
    /// of it ahead of playback (less while it already shows, so it doesn't
    /// come and go).
    pub(super) fn may_show(&self, frame: usize, showing: bool) -> bool {
        if self.complete {
            return true;
        }
        if self.status == FilmStatus::Queued || self.ready == 0 {
            return false;
        }
        let ahead = self.ahead(frame);
        if showing {
            return ahead >= FALL_BACK_AHEAD;
        }
        let fast = self
            .render_fps
            .is_some_and(|rate| rate >= FAST_RENDER * f64::from(self.fps));
        ahead >= TAKE_OVER_AHEAD || (fast && ahead >= FAST_AHEAD)
    }

    /// Whether a player is worth starting at `frame`: the film may show
    /// soon.
    pub(super) fn near(&self, frame: usize) -> bool {
        self.complete || (self.status != FilmStatus::Queued && self.ahead(frame) >= START_AHEAD)
    }
}

/// What to do with a decoded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Release {
    /// Its time has come: show it.
    Show,
    /// Its time has passed (catching up after a seek): drop it unseen.
    Drop,
    /// Its time hasn't come: keep it until it does.
    Hold,
}

/// Which frames go to the decoder, and when each decoded one shows.
#[derive(Debug, Clone)]
pub(super) struct Schedule {
    /// The film's length, or `usize::MAX` while its render hasn't said.
    frames: usize,
    key_every: usize,
    /// False until the first seek: the decoder starts with one.
    started: bool,
    /// The keyframe this run of the decoder started from.
    start: usize,
    /// The next frame to feed.
    fed: usize,
    /// The last frame shown in this run.
    shown: Option<usize>,
}

impl Schedule {
    pub(super) fn new(frames: Option<usize>, key_every: usize) -> Self {
        Self {
            frames: frames.unwrap_or(usize::MAX),
            key_every: key_every.max(1),
            started: false,
            start: 0,
            fed: 0,
            shown: None,
        }
    }

    /// The film's length became known (its render started).
    pub(super) fn set_frames(&mut self, frames: Option<usize>) {
        self.frames = frames.unwrap_or(usize::MAX);
    }

    /// `target`, held at the film's last frame.
    pub(super) fn clamp(&self, target: usize) -> usize {
        target.min(self.frames.saturating_sub(1))
    }

    fn keyframe_before(&self, frame: usize) -> usize {
        frame / self.key_every * self.key_every
    }

    /// Whether reaching `target` means starting over at its keyframe: at
    /// the start, after a jump back, or a jump forward past a keyframe not
    /// yet fed (decoding up to it would only waste time).
    pub(super) fn needs_seek(&self, target: usize) -> bool {
        !self.started
            || target < self.start
            || self.shown.is_some_and(|shown| target < shown)
            || self.keyframe_before(target) > self.fed
    }

    /// Start over at `target`'s keyframe. Returns the frame to read from.
    pub(super) fn seek(&mut self, target: usize) -> usize {
        self.started = true;
        self.start = self.keyframe_before(target);
        self.fed = self.start;
        self.shown = None;
        self.start
    }

    /// The frame to feed next, if one is due for `target`.
    pub(super) fn wants(&self, target: usize) -> Option<usize> {
        (self.started && self.fed < self.frames && self.fed <= target + AHEAD).then_some(self.fed)
    }

    pub(super) fn fed(&mut self) {
        self.fed += 1;
    }

    /// What to do with decoded `frame` while the clock is at `target`.
    pub(super) fn release(&self, frame: usize, target: usize) -> Release {
        if frame + 1 < target {
            Release::Drop
        } else if frame <= target {
            Release::Show
        } else {
            Release::Hold
        }
    }

    pub(super) fn showed(&mut self, frame: usize) {
        self.shown = Some(frame);
    }
}

/// The frame a decoded picture is, from its timestamp in microseconds.
pub(super) fn frame_of(micros: i64, fps: u32) -> usize {
    (micros.max(0) as f64 * f64::from(fps) / 1e6).round() as usize
}

/// The timestamp the decoder gets for `frame`, in microseconds.
pub(super) fn micros_of(frame: usize, fps: u32) -> i64 {
    (frame as f64 * 1e6 / f64::from(fps.max(1))).round() as i64
}

/// The bytes of frames `from..to` out of a read that starts at `from`.
pub(super) fn split_frames(offsets: &[u64], from: usize, to: usize, bytes: &[u8]) -> Vec<Vec<u8>> {
    let base = offsets[from];
    (from..to)
        .map(|frame| {
            let start = (offsets[frame] - base) as usize;
            let end = (offsets[frame + 1] - base) as usize;
            bytes[start..end].to_vec()
        })
        .collect()
}

/// The frames the next read takes, `from` up to the end: a batch (one
/// keyframe's worth first after a seek), never past the ready frames.
/// `None` while the frame `from` isn't rendered yet.
pub(super) fn next_read(from: usize, ready: usize, first: bool, key_every: usize) -> Option<usize> {
    let batch = if first {
        key_every.clamp(1, BATCH)
    } else {
        BATCH
    };
    (from < ready).then(|| (from + batch).min(ready))
}

/// Counts the screen's refreshes from one frame to the next, from when
/// each frame began on the CPU. Those times jitter by milliseconds against
/// the screen (the app may draw two frames close together and then wait),
/// so the count follows a vsync-aligned time that steps a whole refresh at
/// a time and is pulled gently toward the CPU's: a frame that comes 5 ms
/// after the last and one 28 ms after are each one refresh, while a frame
/// that really took two refreshes counts two.
#[derive(Debug, Default, Clone)]
pub(super) struct Refreshes {
    at: Option<Instant>,
}

/// How much of the gap between the vsync-aligned time and the CPU's is
/// closed each frame.
const PHASE_PULL: f64 = 0.1;
/// A gap longer than this between frames (the app stalled, or the visuals
/// stopped) starts the count over.
const STALL: f64 = 0.25;

impl Refreshes {
    /// Refreshes since the last frame (at least one), for a frame
    /// beginning `now` on a screen refreshing every `period` seconds.
    pub(super) fn advance(&mut self, now: Instant, period: f64) -> u32 {
        let Some(at) = self.at else {
            self.at = Some(now);
            return 1;
        };
        let elapsed = if now >= at {
            (now - at).as_secs_f64()
        } else {
            -(at - now).as_secs_f64()
        };
        if !(-period..=STALL).contains(&elapsed) {
            self.at = Some(now);
            return (elapsed / period).round().clamp(1.0, 60.0) as u32;
        }
        let refreshes = (elapsed / period).round().max(1.0);
        let predicted = at + std::time::Duration::from_secs_f64(refreshes * period);
        // Pull toward the CPU's time, a tenth of the way.
        let gap = if now >= predicted {
            (now - predicted).as_secs_f64()
        } else {
            -(predicted - now).as_secs_f64()
        };
        let pull = gap * PHASE_PULL;
        self.at = Some(if pull >= 0.0 {
            predicted + std::time::Duration::from_secs_f64(pull)
        } else {
            predicted - std::time::Duration::from_secs_f64(-pull)
        });
        refreshes as u32
    }

    pub(super) fn reset(&mut self) {
        self.at = None;
    }
}

/// A gap to the song's clock bigger than this is a jump (a seek, a pause
/// ending elsewhere): the film's clock goes straight there.
const CLOCK_SNAP: f64 = 0.15;
/// Otherwise the gap closes by this share each refresh...
const CLOCK_GAIN: f64 = 0.02;
/// ...by this many seconds a refresh at most (2.4% of a 60 Hz refresh).
const CLOCK_SLEW: f64 = 0.0004;

/// The song's position as the film plays it. The song's clock (`PlayClock`)
/// is set again from the audio every half second, each time off by up to a
/// buffer of audio (10 to 20 ms, a frame or more): read raw each refresh,
/// those jumps showed a frame twice and skipped the next. This clock moves
/// exactly a refresh a refresh, and leans toward the song's by a fraction
/// of a millisecond at most, so it follows the song without its jitter.
#[derive(Debug, Default, Clone)]
pub(super) struct FilmClock {
    seconds: Option<f64>,
}

impl FilmClock {
    /// The position for a frame `refreshes` refreshes of `period` seconds
    /// after the last, with the song's clock at `song`.
    pub(super) fn tick(
        &mut self,
        refreshes: u32,
        period: f64,
        song: Option<f64>,
        playing: bool,
    ) -> Option<f64> {
        let Some(song) = song else {
            self.seconds = None;
            return None;
        };
        let next = match self.seconds {
            // Paused, the song's clock stands still: so does the film.
            _ if !playing => song,
            Some(seconds) => {
                let ran = seconds + f64::from(refreshes) * period;
                let gap = song - ran;
                if gap.abs() > CLOCK_SNAP {
                    song
                } else {
                    let most = CLOCK_SLEW * f64::from(refreshes);
                    ran + (gap * CLOCK_GAIN).clamp(-most, most)
                }
            }
            None => song,
        };
        self.seconds = Some(next);
        Some(next)
    }

    pub(super) fn reset(&mut self) {
        self.seconds = None;
    }
}

/// Picks the frame each refresh shows: the next one (as many on as the
/// refreshes since the last frame cover), as long as the film's clock
/// (`ideal`, in frames, fractional) agrees within a frame or so. Only a
/// real drift drops a frame (the clock ran ahead) or repeats one (it fell
/// behind, or the song paused); a jump is a seek.
#[derive(Debug, Default, Clone)]
pub(super) struct Pacer {
    last: Option<usize>,
}

impl Pacer {
    /// The frame for a refresh where the clock reads `ideal` frames, and
    /// `expected` frames of film went by since the last (the refreshes
    /// times the film's frames a refresh: 1 for a 60 fps film on a 60 Hz
    /// screen every refresh, 2 when a refresh was missed).
    pub(super) fn next(&mut self, ideal: f64, expected: f64) -> usize {
        let ideal = ideal.max(0.0);
        let floor = ideal.floor() as usize;
        let chosen = match self.last {
            None => floor,
            Some(last) => {
                let step = last + expected.max(0.0).round() as usize;
                let drift = ideal - step as f64;
                if drift.abs() > SEEK_FRAMES as f64 {
                    floor
                } else if (-0.5..1.5).contains(&drift) {
                    step
                } else {
                    // Ahead by more than a frame and a half: catch up.
                    // Early by more than half a frame: hold back, never
                    // further back than the frame showing.
                    floor.max(last)
                }
            }
        };
        self.last = Some(chosen);
        chosen
    }

    /// The frame last asked for.
    pub(super) fn last(&self) -> Option<usize> {
        self.last
    }

    pub(super) fn reset(&mut self) {
        self.last = None;
    }
}

/// The film's frames as they reached the screen, between two pace reports.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FilmFrames {
    pub shown: u32,
    /// Frames skipped between two refreshes.
    pub dropped: u32,
    /// Refreshes that showed the same frame again while the song played.
    pub repeated: u32,
    /// Refreshes the app missed while the film showed: each makes the film
    /// skip a frame to stay in time, counted in `dropped` too.
    pub missed: u32,
}

/// Counts what the screen showed of the film.
#[derive(Debug, Default, Clone)]
struct FrameCount {
    last: Option<usize>,
    counts: FilmFrames,
}

impl FrameCount {
    fn saw(&mut self, frame: usize, playing: bool) {
        if let Some(last) = self.last {
            match frame.checked_sub(last) {
                Some(0) if playing => self.counts.repeated += 1,
                Some(step) if (2..=SEEK_FRAMES).contains(&step) => {
                    self.counts.dropped += (step - 1) as u32;
                }
                _ => {}
            }
        }
        self.counts.shown += 1;
        self.last = Some(frame);
    }

    fn forget_last(&mut self) {
        self.last = None;
    }
}

/// What the take-over hears each frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Cue {
    /// The index lets the film show here (`IndexView::may_show`).
    pub wanted: bool,
    /// The picture is the frame due (within `SYNC_SLACK`).
    pub synced: bool,
    pub beat: bool,
    pub downbeat: bool,
    /// Come in quickly, not on a bar: the song has only just started.
    pub quick: bool,
}

/// What a frame of the take-over did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Turn {
    None,
    TookOver,
    /// The render is too close behind playback.
    FellBehind,
    /// The picture stayed out of step too long (a seek it didn't catch).
    LostStep,
}

/// Between the live scenes (0) and the film (1).
#[derive(Debug, Clone, Default)]
pub(super) struct Takeover {
    pub mix: f32,
    /// The film is meant to show (fading in, or in).
    showing: bool,
    /// Seconds it has shown out of step.
    unsynced: f32,
    /// Seconds a take-over has waited for its bar.
    waited: f32,
    /// Seconds the fade under way takes.
    fade: f32,
}

impl Takeover {
    pub(super) fn showing(&self) -> bool {
        self.showing
    }

    pub(super) fn step(&mut self, dt: f32, cue: Cue) -> Turn {
        let mut turn = Turn::None;
        if self.showing {
            if !cue.wanted {
                self.showing = false;
                self.fade = if cue.synced { FILM_FADE } else { QUICK_FADE };
                turn = Turn::FellBehind;
            } else if cue.synced {
                self.unsynced = 0.0;
            } else {
                self.unsynced += dt;
                if self.unsynced > HOLD_UNSYNCED {
                    self.showing = false;
                    self.fade = QUICK_FADE;
                    turn = Turn::LostStep;
                }
            }
        } else if cue.wanted && cue.synced {
            self.waited += dt;
            let due = cue.quick
                || cue.downbeat
                || (cue.beat && self.waited >= BAR_WAIT)
                || self.waited >= BEAT_WAIT;
            if due {
                self.showing = true;
                self.unsynced = 0.0;
                self.waited = 0.0;
                self.fade = if cue.quick { QUICK_FADE } else { FILM_FADE };
                turn = Turn::TookOver;
            }
        } else {
            self.waited = 0.0;
        }
        let step = dt / self.fade.max(1e-3);
        if self.showing && self.unsynced == 0.0 {
            self.mix = (self.mix + step).min(1.0);
        } else if !self.showing {
            self.mix = (self.mix - step).max(0.0);
        }
        turn
    }

    /// Show the film at once (a cut from the last song's film).
    pub(super) fn cut_in(&mut self) {
        *self = Self {
            mix: 1.0,
            showing: true,
            fade: FILM_FADE,
            ..Self::default()
        };
    }

    /// Fade out what shows now, over `fade` seconds.
    pub(super) fn let_go(&mut self, fade: f32) {
        self.showing = false;
        self.unsynced = 0.0;
        self.waited = 0.0;
        self.fade = fade;
    }
}

/// Which film picture a frame draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Picture {
    /// The song's own film.
    Current,
    /// The last song's last frame, held while this song's film comes up.
    Leaving,
}

/// What `FilmShow::update` decided for this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Plan {
    /// 0 to 1: how much of the film covers the live scenes.
    pub mix: f32,
    pub picture: Option<Picture>,
}

impl Plan {
    /// The live scenes are needed under (or instead of) the film.
    pub(super) fn live(&self) -> bool {
        self.picture.is_none() || self.mix < 1.0
    }
}

/// The song the show is on, for its reports.
struct SongNow {
    entry_id: String,
    started: Instant,
    took_over: bool,
    fell_back: u32,
    told_cannot: bool,
}

/// Reports from the film to the server's log: (level, line).
pub(super) type Lines = Vec<(log::Level, String)>;

/// The film's side of the visuals: its player, the last song's frame held
/// over a change of song, and when the film shows. Lives on the UI thread.
#[derive(Default)]
pub(super) struct FilmShow {
    player: Option<Player>,
    /// The last song's player, stopped, its last frame still in its
    /// texture, and how long it has held.
    leaving: Option<(Player, f32)>,
    takeover: Takeover,
    pacer: Pacer,
    /// The screen's refreshes between frames, and the song's position as
    /// the film plays it: see `Refreshes` and `FilmClock`.
    refreshes: Refreshes,
    clock: FilmClock,
    /// Refreshes since the last frame, as of this frame.
    refreshes_now: u32,
    /// The frame the next refresh should show, asked of the player only
    /// after this frame took its picture (`latched`): asked before, the
    /// decoder raced the picture, which sometimes got the new frame and
    /// sometimes the last, showing one twice and skipping the next.
    next_target: Option<usize>,
    frames: FrameCount,
    /// The film that failed to play this song: (video, why).
    failed: Option<(String, String)>,
    song: Option<SongNow>,
    /// The frame the picture showed last, as the player latched it.
    latched: Option<usize>,
}

impl FilmShow {
    /// Decide this frame: start and stop the player as songs and renders
    /// come and go, pick the frame due next, and move between the live
    /// scenes and the film. `can_draw`: the GPU can sample video. `period`:
    /// the screen's seconds a refresh. `show_ahead`: how long a frame takes
    /// to reach the screen (`Listener::show_ahead`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update(
        &mut self,
        gl: &glow::Context,
        can_draw: bool,
        entry_id: &str,
        source: Option<&Arc<FilmSource>>,
        seconds: Option<f64>,
        playing: bool,
        beat: (bool, bool),
        dt: f32,
        period: f64,
        show_ahead: f64,
        lines: &mut Lines,
    ) -> Plan {
        let now = Instant::now();
        self.next_target = None;
        self.refreshes_now = self.refreshes.advance(now, period);
        if self
            .song
            .as_ref()
            .is_none_or(|song| song.entry_id != entry_id)
        {
            self.new_song(gl, entry_id, now);
        }
        let song = self.song.as_mut().expect("set above");
        if let Some(source) = source
            && !can_draw
            && !song.told_cannot
        {
            song.told_cannot = true;
            let video_id = source.index().video_id.clone();
            lines.push((
                log::Level::Warn,
                format!(
                    "visuals: no film for {video_id}: this GPU can't sample video \
                     (no GL_OES_EGL_image_external_essl3)"
                ),
            ));
        }
        let source = source.filter(|_| can_draw).filter(|source| {
            let video_id = &source.index().video_id;
            self.failed
                .as_ref()
                .is_none_or(|(failed, _)| failed != video_id)
        });
        let view = source.map(|source| {
            let index = source.index();
            (index.video_id.clone(), index.view())
        });
        // A player of another film, or of an older render, stops.
        if let Some(player) = &self.player
            && view.as_ref().is_none_or(|(video_id, view)| {
                video_id != player.video_id() || view.generation != player.generation()
            })
        {
            self.retire(gl);
        }
        let smooth = self
            .clock
            .tick(self.refreshes_now, period, seconds, playing);
        let fps = view.as_ref().map_or(0.0, |(_, view)| f64::from(view.fps));
        let ideal = smooth
            .filter(|_| view.is_some())
            .map(|seconds| ideal_frame(seconds, film_lead(period, show_ahead), fps));
        let due = ideal.map(|ideal| ideal.max(0.0).floor() as usize);

        // Start the player once the film is near.
        if self.player.is_none()
            && let (Some(source), Some((video_id, view)), Some(due)) = (source, &view, due)
            && view.near(due)
        {
            match Player::start(gl, source) {
                Ok(player) => {
                    log::info!(
                        "visuals: playing the film of {video_id} ({}, {} of {} frames ready)",
                        view.status_name(),
                        view.ready,
                        view.frames
                            .map_or("?".to_owned(), |frames| frames.to_string())
                    );
                    self.player = Some(player);
                    self.pacer.reset();
                    self.frames.forget_last();
                    self.latched = None;
                }
                Err(error) => {
                    lines.push((
                        log::Level::Warn,
                        format!("visuals: no film for {video_id}: {error}"),
                    ));
                    self.failed = Some((video_id.clone(), error));
                }
            }
        }
        if let Some(player) = &self.player
            && let Some(error) = player.failure()
        {
            lines.push((
                log::Level::Warn,
                format!(
                    "visuals: the film of {} stopped: {error}; live scenes for the rest of the song",
                    player.video_id()
                ),
            ));
            self.failed = Some((player.video_id().to_owned(), error));
            self.retire(gl);
        }

        // The frame the next refresh shows, and whether the picture is in
        // step with the one asked for last.
        let asked = self.pacer.last();
        let synced = self.player.is_some()
            && self
                .latched
                .zip(asked)
                .is_some_and(|(latched, asked)| latched.abs_diff(asked) <= SYNC_SLACK);
        if let (Some(player), Some(ideal)) = (&self.player, ideal) {
            let expected = f64::from(self.refreshes_now) * period * fps;
            let target = self.pacer.next(ideal, expected);
            self.next_target = Some(player.clamp(target));
        }

        // Held over from the last song, this song's film isn't showing yet:
        // it must be as far ahead as any take-over.
        let showing = self.takeover.showing() && self.leaving.is_none();
        let wanted = self.player.is_some()
            && view
                .as_ref()
                .zip(due)
                .is_some_and(|((_, view), due)| view.may_show(due, showing));
        let song_seconds = seconds.unwrap_or(0.0);

        // The last song's frame holds until this song's film is in step,
        // briefly; then it fades into the live scenes.
        if let Some((_, held)) = &mut self.leaving {
            *held += dt;
            let held = *held;
            if wanted && synced {
                if let Some((player, _)) = self.leaving.take() {
                    player.stop(gl);
                }
                self.takeover.cut_in();
                let song = self.song.as_mut().expect("set above");
                song.took_over = true;
                lines.push((
                    log::Level::Info,
                    took_over_line(
                        view.as_ref(),
                        song_seconds,
                        now - song.started,
                        "cut from the last song's film",
                    ),
                ));
            } else {
                // Until its first answer, the song's film may yet come.
                let coming = view
                    .as_ref()
                    .is_none_or(|(_, view)| view.near(due.unwrap_or(0)));
                if self.takeover.showing() && (!coming || held > LEAVING_HOLD) {
                    self.takeover.let_go(QUICK_FADE * 2.0);
                }
                if !self.takeover.showing() {
                    self.takeover.step(dt, Cue::default());
                }
                let framed = self
                    .leaving
                    .as_ref()
                    .is_some_and(|(player, _)| player.transform().is_some());
                if self.takeover.mix > 0.0 && framed {
                    return Plan {
                        mix: self.takeover.mix,
                        picture: Some(Picture::Leaving),
                    };
                }
                self.drop_leaving(gl);
            }
        }
        let song = self.song.as_mut().expect("set above");

        let cue = Cue {
            wanted,
            synced,
            beat: beat.0,
            downbeat: beat.1,
            quick: song_seconds < SONG_START,
        };
        match self.takeover.step(dt, cue) {
            Turn::TookOver if !song.took_over => {
                song.took_over = true;
                lines.push((
                    log::Level::Info,
                    took_over_line(
                        view.as_ref(),
                        song_seconds,
                        now - song.started,
                        if cue.quick {
                            "at the song's start"
                        } else {
                            "on a bar"
                        },
                    ),
                ));
            }
            turn @ (Turn::FellBehind | Turn::LostStep) => {
                song.fell_back += 1;
                if song.fell_back <= 3 {
                    let why = if turn == Turn::FellBehind {
                        "playback came too close to the render"
                    } else {
                        "the picture fell out of step"
                    };
                    let ready = view.as_ref().map_or(0.0, |(_, view)| {
                        view.ready as f64 / f64::from(view.fps.max(1))
                    });
                    lines.push((
                        log::Level::Info,
                        format!(
                            "visuals: live scenes again at {song_seconds:.1} s: {why} \
                             ({ready:.1} s of film ready)"
                        ),
                    ));
                }
            }
            _ => {}
        }
        Plan {
            mix: self.takeover.mix,
            // Never a picture without a frame in it: the scenes draw then.
            picture: (self.takeover.mix > 0.0
                && self
                    .player
                    .as_ref()
                    .is_some_and(|player| player.transform().is_some()))
            .then_some(Picture::Current),
        }
    }

    /// The current player, to take its newest frame each frame.
    pub(super) fn current(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    /// The current player and the last song's, whose pictures a frame may
    /// draw.
    pub(super) fn players(&self) -> (Option<&Player>, Option<&Player>) {
        (
            self.player.as_ref(),
            self.leaving.as_ref().map(|(player, _)| player),
        )
    }

    /// The current player latched `frame` (or nothing new) into its
    /// texture: now it may decode toward the frame the next refresh shows.
    pub(super) fn latched(&mut self, frame: Option<usize>, drawn: bool, playing: bool) {
        if let (Some(player), Some(target)) = (&self.player, self.next_target.take()) {
            player.set_target(target);
        }
        if let Some(frame) = frame {
            self.latched = Some(frame);
            if drawn {
                self.frames.saw(frame, playing);
                self.frames.counts.missed += self.refreshes_now.saturating_sub(1);
            }
        }
        if !drawn {
            self.frames.forget_last();
        }
    }

    /// How much the film covered the scenes, as of the last frame.
    pub(super) fn mix(&self) -> f32 {
        self.takeover.mix
    }

    /// The counts since the last call.
    pub(super) fn take_frames(&mut self) -> FilmFrames {
        std::mem::take(&mut self.frames.counts)
    }

    /// Stop everything (the visuals stop). Without `gl` (the context is
    /// gone), the players are dropped without GL calls.
    pub(super) fn stop(&mut self, gl: Option<&glow::Context>) {
        for player in self
            .player
            .take()
            .into_iter()
            .chain(self.leaving.take().map(|(player, _)| player))
        {
            // Without the context, it is dropped here, without GL calls.
            if let Some(gl) = gl {
                player.stop(gl);
            }
        }
        self.takeover = Takeover::default();
        self.song = None;
        self.latched = None;
        self.next_target = None;
        self.refreshes.reset();
        self.clock.reset();
    }

    fn new_song(&mut self, gl: &glow::Context, entry_id: &str, now: Instant) {
        // The film showing holds its last frame over the change.
        self.drop_leaving(gl);
        if self.takeover.mix > 0.0 && self.latched.is_some() {
            if let Some(mut player) = self.player.take() {
                player.halt();
                self.leaving = Some((player, 0.0));
            }
        } else {
            self.takeover = Takeover::default();
        }
        if let Some(player) = self.player.take() {
            player.stop(gl);
        }
        if self.leaving.is_some() {
            self.takeover.cut_in();
        }
        self.pacer.reset();
        self.frames.forget_last();
        self.latched = None;
        self.failed = None;
        self.song = Some(SongNow {
            entry_id: entry_id.to_owned(),
            started: now,
            took_over: false,
            fell_back: 0,
            told_cannot: false,
        });
    }

    /// The player stops: its last frame holds while the film fades out.
    fn retire(&mut self, gl: &glow::Context) {
        let Some(mut player) = self.player.take() else {
            return;
        };
        self.latched = None;
        self.pacer.reset();
        self.frames.forget_last();
        if self.takeover.mix > 0.0 && self.leaving.is_none() {
            player.halt();
            self.leaving = Some((player, LEAVING_HOLD));
            self.takeover.let_go(QUICK_FADE * 2.0);
        } else {
            player.stop(gl);
            self.takeover = Takeover::default();
        }
    }

    fn drop_leaving(&mut self, gl: &glow::Context) {
        if let Some((player, _)) = self.leaving.take() {
            player.stop(gl);
        }
    }
}

impl IndexView {
    fn status_name(&self) -> &'static str {
        match self.status {
            FilmStatus::Queued => "queued",
            FilmStatus::Rendering => "rendering",
            FilmStatus::Ready => "ready",
        }
    }
}

/// The server's line when a film takes over a song.
fn took_over_line(
    view: Option<&(String, IndexView)>,
    seconds: f64,
    after: std::time::Duration,
    how: &str,
) -> String {
    let (video_id, state) = view.map_or(("?".to_owned(), String::new()), |(video_id, view)| {
        let state = if view.complete {
            "rendered".to_owned()
        } else {
            format!(
                "rendering, {:.0} s ahead{}",
                view.ahead((seconds * f64::from(view.fps)) as usize),
                view.render_fps
                    .map_or(String::new(), |rate| format!(" at {rate:.0} fps"))
            )
        };
        (video_id.clone(), format!(" ({state})"))
    });
    format!(
        "visuals: the film of {video_id} took over at {seconds:.1} s into the song, \
         {:.1} s after it started here, {how}{state}",
        after.as_secs_f64()
    )
}

/// Players for the platforms without a hardware decoder here: none.
#[cfg(not(target_os = "android"))]
pub struct Player;

#[cfg(not(target_os = "android"))]
impl Player {
    pub fn start(_gl: &glow::Context, _source: &Arc<FilmSource>) -> Result<Self, String> {
        Err("no video decoder on this platform".into())
    }

    pub fn video_id(&self) -> &str {
        ""
    }

    pub fn generation(&self) -> u64 {
        0
    }

    pub fn clamp(&self, target: usize) -> usize {
        target
    }

    pub fn set_target(&self, _frame: usize) {}

    pub fn failure(&self) -> Option<String> {
        None
    }

    pub fn texture(&self) -> glow::Texture {
        unreachable!("no player starts here")
    }

    pub fn transform(&self) -> Option<[f32; 16]> {
        None
    }

    pub fn latch(&mut self) -> Option<usize> {
        None
    }

    pub fn halt(&mut self) {}

    pub fn stop(self, _gl: &glow::Context) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a schedule against a decoder that decodes each fed frame at once.
    struct Run {
        schedule: Schedule,
        decoded: std::collections::VecDeque<usize>,
        held: Option<usize>,
        shown: Vec<usize>,
        dropped: Vec<usize>,
    }

    impl Run {
        fn new(frames: usize) -> Self {
            Self {
                schedule: Schedule::new(Some(frames), 60),
                decoded: Default::default(),
                held: None,
                shown: Vec::new(),
                dropped: Vec::new(),
            }
        }

        fn step(&mut self, target: usize) {
            let target = self.schedule.clamp(target);
            if self.schedule.needs_seek(target) {
                self.schedule.seek(target);
                self.decoded.clear();
                self.held = None;
            }
            while let Some(frame) = self.schedule.wants(target) {
                self.decoded.push_back(frame);
                self.schedule.fed();
            }
            self.release(target);
        }

        fn release(&mut self, target: usize) {
            while let Some(frame) = self.held.take().or_else(|| self.decoded.pop_front()) {
                match self.schedule.release(frame, target) {
                    Release::Show => {
                        self.schedule.showed(frame);
                        self.shown.push(frame);
                    }
                    Release::Drop => self.dropped.push(frame),
                    Release::Hold => {
                        self.held = Some(frame);
                        break;
                    }
                }
            }
        }
    }

    #[test]
    fn plays_each_frame_on_its_turn() {
        let mut run = Run::new(600);
        for target in 0..200 {
            run.step(target);
        }
        assert_eq!(run.shown, (0..200).collect::<Vec<_>>());
        assert!(run.dropped.is_empty());
        // A few frames ahead are fed, no more.
        assert_eq!(run.schedule.fed, 199 + AHEAD + 1);
    }

    #[test]
    fn a_pause_holds_the_frame() {
        let mut run = Run::new(600);
        for target in 0..80 {
            run.step(target);
        }
        for _ in 0..40 {
            run.step(79);
        }
        assert_eq!(run.shown.last(), Some(&79));
        assert_eq!(run.shown.len(), 80);
    }

    #[test]
    fn starting_mid_song_decodes_from_the_keyframe_and_shows_the_frame() {
        let mut run = Run::new(12_000);
        run.step(2468);
        assert_eq!(run.schedule.start, 2460);
        assert_eq!(run.dropped, (2460..2467).collect::<Vec<_>>());
        assert_eq!(run.shown, vec![2467, 2468]);
    }

    #[test]
    fn a_seek_back_starts_over_and_a_seek_ahead_skips_ahead() {
        let mut run = Run::new(12_000);
        for target in 1200..1240 {
            run.step(target);
        }
        run.step(200);
        assert_eq!(run.schedule.start, 180);
        assert_eq!(run.shown.last(), Some(&200));
        // Within the frames already fed: no seek.
        run.step(210);
        assert_eq!(run.schedule.start, 180);
        // Past the next keyframe: start there.
        run.step(1000);
        assert_eq!(run.schedule.start, 960);
        assert_eq!(run.shown.last(), Some(&1000));
    }

    #[test]
    fn the_end_holds_the_last_frame() {
        let mut run = Run::new(100);
        for target in 0..130 {
            run.step(target);
        }
        assert_eq!(run.schedule.fed, 100);
        assert_eq!(run.shown.last(), Some(&99));
        // A film still rendering has no end yet.
        let open = Schedule::new(None, 60);
        assert_eq!(open.clamp(1_000_000), 1_000_000);
    }

    #[test]
    fn timestamps_round_trip_at_60_fps() {
        for frame in [0, 1, 59, 60, 61, 5553, 21_599] {
            assert_eq!(frame_of(micros_of(frame, 60), 60), frame);
        }
        assert_eq!(micros_of(1, 60), 16_667);
    }

    #[test]
    fn splits_a_read_into_frames() {
        let offsets = [0, 3, 5, 9, 10];
        // Frames 1 and 2: bytes 3 up to 9 of the stream.
        let bytes = [1u8, 2, 3, 4, 5, 6];
        assert_eq!(
            split_frames(&offsets, 1, 3, &bytes),
            vec![vec![1u8, 2], vec![3, 4, 5, 6]]
        );
    }

    #[test]
    fn reads_only_frames_that_are_rendered() {
        // After a seek, a keyframe's worth first; then two seconds.
        assert_eq!(next_read(120, 1000, true, 60), Some(180));
        assert_eq!(next_read(180, 1000, false, 60), Some(300));
        // Never past the ready frames, and nothing while there are none.
        assert_eq!(next_read(900, 950, false, 60), Some(950));
        assert_eq!(next_read(950, 950, false, 60), None);
    }

    fn answer(
        status: FilmStatus,
        render: &str,
        from: u64,
        ready: u64,
        frames: Option<u64>,
    ) -> TvFilm {
        // Frame n is 1000 + n bytes long, from byte 0.
        let start = |n: u64| n * 1000 + n * (n.max(1) - 1) / 2;
        TvFilm {
            video_id: "song".into(),
            status,
            engine: "e1".into(),
            render: render.into(),
            fps: 60,
            width: 1920,
            height: 1080,
            keyframe_every: 60,
            frames,
            ready_frames: ready,
            render_fps: (status == FilmStatus::Rendering).then_some(180.0),
            offsets_from: from,
            offsets: if from > ready || ready == 0 {
                Vec::new()
            } else {
                (from..=ready).map(start).collect()
            },
            stream_path: format!("/tv/film.h264?videoId=song&engine=e1&render={render}"),
        }
    }

    #[test]
    fn the_index_grows_as_the_film_renders() {
        let queued = answer(FilmStatus::Queued, "", 0, 0, None);
        let mut index = FilmIndex::new(&queued).expect("a first answer");
        assert_eq!(index.ready(), 0);
        assert!(index.wants_more());
        assert_eq!(index.ask_from(), 0);

        // The render starts: a new render id, from frame 0.
        let first = answer(FilmStatus::Rendering, "r1", 0, 150, Some(600));
        assert_eq!(index.merge(&first), Merged::Replaced);
        let generation = index.generation;
        assert_eq!(index.ready(), 150);
        assert_eq!(index.ask_from(), 150);
        assert_eq!(index.offsets, first.offsets);

        // Then only what is new, its first offset where the last ended.
        let more = answer(FilmStatus::Rendering, "r1", 150, 400, Some(600));
        assert_eq!(index.merge(&more), Merged::Grew);
        assert_eq!(index.ready(), 400);
        assert_eq!(index.generation, generation);
        // Nothing new: one offset, the end; the index stays.
        let same = answer(FilmStatus::Rendering, "r1", 400, 400, Some(600));
        assert_eq!(index.merge(&same), Merged::Grew);
        assert_eq!(index.ready(), 400);

        let done = answer(FilmStatus::Ready, "r1", 400, 600, Some(600));
        assert_eq!(index.merge(&done), Merged::Grew);
        assert!(index.complete());
        assert!(!index.wants_more());
        // The same as the server's whole index.
        assert_eq!(
            index.offsets,
            answer(FilmStatus::Ready, "r1", 0, 600, Some(600)).offsets
        );
    }

    #[test]
    fn a_new_render_throws_the_old_offsets_away() {
        let mut index =
            FilmIndex::new(&answer(FilmStatus::Rendering, "r1", 0, 300, Some(600))).expect("first");
        let generation = index.generation;
        // A part of another render can't be pieced on: ask from 0 again.
        let other = answer(FilmStatus::Rendering, "r2", 300, 320, Some(600));
        assert_eq!(index.merge(&other), Merged::Refused);
        assert!(index.stale);
        assert_eq!(index.ask_from(), 0);
        assert!(index.wants_more());
        // The whole of the new one replaces it, and players start over.
        let whole = answer(FilmStatus::Rendering, "r2", 0, 320, Some(600));
        assert_eq!(index.merge(&whole), Merged::Replaced);
        assert_eq!(index.generation, generation + 1);
        assert_eq!(index.ready(), 320);
        assert!(!index.stale);
        // The stream answering 404 marks it stale the same way.
        index.stale = true;
        assert_eq!(index.ask_from(), 0);
        let again = answer(FilmStatus::Ready, "r2", 0, 600, Some(600));
        assert_eq!(index.merge(&again), Merged::Replaced);
        assert_eq!(index.generation, generation + 2);
        // Back to the queue (its render stopped): no frames at all.
        let queued = answer(FilmStatus::Queued, "", 0, 0, None);
        assert_eq!(index.merge(&queued), Merged::Replaced);
        assert_eq!(index.ready(), 0);
    }

    #[test]
    fn an_answer_that_does_not_fit_is_refused() {
        let mut index =
            FilmIndex::new(&answer(FilmStatus::Rendering, "r1", 0, 100, Some(600))).expect("first");
        // A gap: frames 120 on, when 100 are known.
        let gap = answer(FilmStatus::Rendering, "r1", 120, 200, Some(600));
        assert_eq!(index.merge(&gap), Merged::Refused);
        assert_eq!(index.ask_from(), 0);
        // Offsets that go backwards.
        let mut index =
            FilmIndex::new(&answer(FilmStatus::Rendering, "r1", 0, 100, Some(600))).expect("first");
        let mut broken = answer(FilmStatus::Rendering, "r1", 100, 110, Some(600));
        broken.offsets.swap(2, 3);
        assert_eq!(index.merge(&broken), Merged::Refused);
        // A first answer must start at 0.
        assert!(FilmIndex::new(&answer(FilmStatus::Rendering, "r1", 50, 100, Some(600))).is_none());
        // Every fixture is a sane answer.
        for name in ["film-queued.json", "film-rendering.json", "film-ready.json"] {
            let text = std::fs::read_to_string(format!(
                "{}/../../fixtures/tv/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .expect("fixture");
            let film: TvFilm = serde_json::from_str(&text).expect("decodes");
            assert!(sane(&film), "{name}");
        }
    }

    fn view(status: FilmStatus, ready: usize, render_fps: Option<f64>) -> IndexView {
        IndexView {
            status,
            fps: 60,
            ready,
            frames: Some(18_000),
            render_fps,
            complete: status == FilmStatus::Ready,
            generation: 1,
        }
    }

    #[test]
    fn the_film_takes_over_well_ahead_and_falls_back_close() {
        let at = 60 * 30; // 30 s into the song.
        let s = |seconds: f64| at + (seconds * 60.0) as usize;
        // A finished film always may.
        assert!(view(FilmStatus::Ready, 18_000, None).may_show(at, false));
        // A queued one never.
        assert!(!view(FilmStatus::Queued, 0, None).may_show(0, false));
        // A slow render: ten seconds ahead.
        let slow = Some(50.0);
        assert!(!view(FilmStatus::Rendering, s(9.9), slow).may_show(at, false));
        assert!(view(FilmStatus::Rendering, s(10.0), slow).may_show(at, false));
        // A fast one (at least 1.5 × 60 fps): four.
        let fast = Some(90.0);
        assert!(!view(FilmStatus::Rendering, s(3.9), fast).may_show(at, false));
        assert!(view(FilmStatus::Rendering, s(4.0), fast).may_show(at, false));
        assert!(!view(FilmStatus::Rendering, s(4.0), Some(89.0)).may_show(at, false));
        // Once showing, it stays until playback is two seconds from the render.
        assert!(view(FilmStatus::Rendering, s(2.0), slow).may_show(at, true));
        assert!(!view(FilmStatus::Rendering, s(1.9), slow).may_show(at, true));
        // Past the render (a seek ahead): no.
        assert!(!view(FilmStatus::Rendering, s(0.0) - 600, fast).may_show(at, true));
        // The player starts two seconds before the render's reach.
        assert!(view(FilmStatus::Rendering, s(2.0), slow).near(at));
        assert!(!view(FilmStatus::Rendering, s(1.0), slow).near(at));
    }

    fn frames(takeover: &mut Takeover, seconds: f32, cue: Cue) -> Vec<Turn> {
        (0..(seconds * 60.0).round() as usize)
            .map(|_| takeover.step(1.0 / 60.0, cue))
            .filter(|turn| *turn != Turn::None)
            .collect()
    }

    #[test]
    fn the_film_comes_in_on_a_bar_and_fades() {
        let ready = Cue {
            wanted: true,
            synced: true,
            ..Cue::default()
        };
        let mut takeover = Takeover::default();
        // In step, but waits for a bar...
        assert!(frames(&mut takeover, 1.0, ready).is_empty());
        assert_eq!(takeover.mix, 0.0);
        // ...and fades in over 0.8 s from it.
        let bar = Cue {
            downbeat: true,
            beat: true,
            ..ready
        };
        assert_eq!(takeover.step(1.0 / 60.0, bar), Turn::TookOver);
        frames(&mut takeover, 0.4, ready);
        assert!((takeover.mix - 0.52).abs() < 0.03, "{}", takeover.mix);
        frames(&mut takeover, 0.5, ready);
        assert_eq!(takeover.mix, 1.0);

        // Without a bar it goes on a beat after 2.6 s, or anyway after 3.5.
        let mut takeover = Takeover::default();
        assert!(frames(&mut takeover, 3.4, ready).is_empty());
        assert_eq!(frames(&mut takeover, 0.2, ready), vec![Turn::TookOver]);

        // At the song's start, at once and quickly.
        let mut takeover = Takeover::default();
        let start = Cue {
            quick: true,
            ..ready
        };
        assert_eq!(takeover.step(1.0 / 60.0, start), Turn::TookOver);
        frames(&mut takeover, 0.25, start);
        assert_eq!(takeover.mix, 1.0);

        // Never before the picture is in step.
        let mut takeover = Takeover::default();
        let unsynced = Cue {
            synced: false,
            ..bar
        };
        assert!(frames(&mut takeover, 5.0, unsynced).is_empty());
        assert_eq!(takeover.mix, 0.0);
    }

    #[test]
    fn the_film_gives_way_when_the_render_is_caught_and_comes_back() {
        let ready = Cue {
            wanted: true,
            synced: true,
            downbeat: true,
            ..Cue::default()
        };
        let mut takeover = Takeover::default();
        frames(&mut takeover, 1.0, ready);
        assert_eq!(takeover.mix, 1.0);
        // Playback caught the render: a fade out, over 0.8 s.
        let behind = Cue {
            wanted: false,
            ..ready
        };
        assert_eq!(frames(&mut takeover, 0.4, behind), vec![Turn::FellBehind]);
        assert!(takeover.mix > 0.4 && takeover.mix < 0.6, "{}", takeover.mix);
        frames(&mut takeover, 0.5, behind);
        assert_eq!(takeover.mix, 0.0);
        // The render got ahead again: back on the next bar.
        assert_eq!(frames(&mut takeover, 1.0, ready), vec![Turn::TookOver]);
        assert_eq!(takeover.mix, 1.0);
    }

    #[test]
    fn a_seek_holds_the_frame_while_the_decoder_catches_up() {
        let ready = Cue {
            wanted: true,
            synced: true,
            downbeat: true,
            ..Cue::default()
        };
        let mut takeover = Takeover::default();
        frames(&mut takeover, 1.0, ready);
        // Out of step for half a second: the film holds, fully.
        let seeking = Cue {
            synced: false,
            ..ready
        };
        assert!(frames(&mut takeover, 0.5, seeking).is_empty());
        assert_eq!(takeover.mix, 1.0);
        assert!(frames(&mut takeover, 0.1, ready).is_empty());
        // Out of step for longer: the live scenes, quickly.
        assert_eq!(frames(&mut takeover, 1.1, seeking), vec![Turn::LostStep]);
        frames(&mut takeover, 0.3, seeking);
        assert_eq!(takeover.mix, 0.0);
    }

    #[test]
    fn the_pacer_shows_each_frame_once_at_60_fps_despite_jitter() {
        let mut pacer = Pacer::default();
        let mut shown = Vec::new();
        // The clock read at each refresh, jittering by up to a third of a
        // frame, the frames' boundaries right where it reads.
        for refresh in 0..600usize {
            let jitter = [0.3, -0.3, 0.1, -0.2, 0.25][refresh % 5];
            shown.push(pacer.next(100.0 + refresh as f64 + jitter, 1.0));
        }
        let steps: Vec<usize> = shown.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(steps.iter().all(|step| *step == 1), "{steps:?}");
    }

    #[test]
    fn the_pacer_drops_or_repeats_only_on_real_drift() {
        let mut pacer = Pacer::default();
        // A clock 1% fast against the screen: a frame dropped now and then.
        let fast: Vec<usize> = (0..600)
            .map(|refresh| pacer.next(refresh as f64 * 1.01, 1.0))
            .collect();
        let dropped: usize = fast.windows(2).map(|pair| pair[1] - pair[0] - 1).sum();
        assert!((5..=7).contains(&dropped), "{dropped}");
        // 1% slow: one repeated now and then, never one shown early.
        let mut pacer = Pacer::default();
        let slow: Vec<usize> = (0..600)
            .map(|refresh| pacer.next(refresh as f64 * 0.99, 1.0))
            .collect();
        let repeated = slow.windows(2).filter(|pair| pair[0] == pair[1]).count();
        assert!((5..=7).contains(&repeated), "{repeated}");
        for (refresh, frame) in slow.iter().enumerate() {
            assert!(*frame as f64 <= refresh as f64 * 0.99 + 0.5);
        }
        // A pause holds the frame.
        let mut pacer = Pacer::default();
        pacer.next(500.2, 1.0);
        assert_eq!(
            (0..30).map(|_| pacer.next(500.2, 1.0)).collect::<Vec<_>>(),
            vec![500; 30]
        );
        // A seek either way goes straight there.
        assert_eq!(pacer.next(2000.7, 1.0), 2000);
        assert_eq!(pacer.next(10.0, 1.0), 10);
        assert_eq!(pacer.next(11.0, 1.0), 11);
    }

    /// A TV as the reports describe it: frames begin on the CPU up to a
    /// few ms either side of the screen's refresh, sometimes two close
    /// together; the song's clock is set again from the audio every half
    /// second, off by up to 12 ms each time. Plays `seconds` of a 60 fps
    /// film on a screen of `hz`, `missing` every so many refreshes (0:
    /// none), and returns each frame picked, with the refreshes since the
    /// last.
    fn play(seconds: f64, hz: f64, missing: usize) -> Vec<(usize, u32)> {
        let period = 1.0 / hz;
        let start = Instant::now();
        let mut refreshes = Refreshes::default();
        let mut clock = FilmClock::default();
        let mut pacer = Pacer::default();
        let mut picked = Vec::new();
        // The song's clock: its reading and when it was set.
        let mut anchor = (30.0, 0.0);
        let noise = [0.012, -0.008, 0.003, -0.012, 0.007, -0.002, 0.010];
        let jitter = [0.004, -0.003, 0.0, 0.002, -0.004, 0.001, -0.002, 0.003];
        let mut refresh = 0usize;
        while (refresh as f64) * period < seconds {
            refresh += 1;
            if missing > 0 && refresh % missing == 0 {
                refresh += 1;
            }
            let vsync = refresh as f64 * period;
            // Every 40th frame is drawn 11 ms early, the next on time.
            let early = if refresh % 40 == 0 { -0.011 } else { 0.0 };
            let began = vsync + jitter[refresh % jitter.len()] + early;
            let set_every = 0.5;
            if began - anchor.1 >= set_every {
                let sets = (began / set_every).floor() as usize;
                anchor = (30.0 + began + noise[sets % noise.len()], began);
            }
            let song = anchor.0 + (began - anchor.1);
            let now = start + std::time::Duration::from_secs_f64(began);
            let elapsed = refreshes.advance(now, period);
            let seconds = clock.tick(elapsed, period, Some(song), true).unwrap();
            let expected = f64::from(elapsed) * period * 60.0;
            let lead = film_lead(period, super::super::music::SHOW_AHEAD);
            picked.push((
                pacer.next(ideal_frame(seconds, lead, 60.0), expected),
                elapsed,
            ));
        }
        picked
    }

    #[test]
    fn a_locked_screen_shows_every_frame_once_through_the_clocks_jitter() {
        let picked = play(60.0, 60.0, 0);
        // After the first second, every refresh the next frame.
        let steps: Vec<usize> = picked[60..]
            .windows(2)
            .map(|pair| pair[1].0 - pair[0].0)
            .collect();
        assert!(steps.iter().all(|step| *step == 1), "{steps:?}");
        assert!(picked.iter().all(|(_, elapsed)| *elapsed == 1));
    }

    #[test]
    fn a_missed_refresh_skips_one_frame_and_stays_in_time() {
        let picked = play(30.0, 60.0, 90);
        for pair in picked[60..].windows(2) {
            let ((from, _), (to, elapsed)) = (pair[0], pair[1]);
            assert_eq!(to - from, elapsed as usize, "{pair:?}");
        }
    }

    #[test]
    fn a_50_hz_screen_drops_every_sixth_frame_evenly() {
        let picked = play(30.0, 50.0, 0);
        let steps: Vec<usize> = picked[50..]
            .windows(2)
            .map(|pair| pair[1].0 - pair[0].0)
            .collect();
        assert!(steps.iter().all(|step| (1..=2).contains(step)), "{steps:?}");
        let skips = steps.iter().filter(|step| **step == 2).count();
        let expected = steps.len() / 5;
        assert!(skips.abs_diff(expected) <= 2, "{skips} of {}", steps.len());
    }

    #[test]
    fn the_film_clock_follows_a_seek_and_a_pause_at_once() {
        let mut clock = FilmClock::default();
        let period = 1.0 / 60.0;
        assert_eq!(clock.tick(1, period, Some(10.0), true), Some(10.0));
        // A jump of a second: straight there.
        assert_eq!(clock.tick(1, period, Some(11.0), true), Some(11.0));
        // Paused: exactly the song's position, frame after frame.
        assert_eq!(clock.tick(1, period, Some(11.2), false), Some(11.2));
        assert_eq!(clock.tick(1, period, Some(11.2), false), Some(11.2));
        // A small gap closes slowly: a fraction of a millisecond a refresh.
        let next = clock
            .tick(1, period, Some(11.2 + period + 0.01), true)
            .unwrap();
        assert!(
            (next - (11.2 + period)).abs() <= CLOCK_SLEW + 1e-9,
            "{next}"
        );
        assert_eq!(clock.tick(1, period, None, true), None);
    }

    #[test]
    fn refreshes_are_counted_through_the_cpus_jitter() {
        let start = Instant::now();
        let at = |ms: f64| start + std::time::Duration::from_secs_f64(ms / 1000.0);
        let period = 1.0 / 60.0;
        let mut refreshes = Refreshes::default();
        assert_eq!(refreshes.advance(at(0.0), period), 1);
        // Two frames close together, then a long wait: one refresh each.
        assert_eq!(refreshes.advance(at(5.0), period), 1);
        assert_eq!(refreshes.advance(at(33.3), period), 1);
        assert_eq!(refreshes.advance(at(50.0), period), 1);
        // A frame that took two refreshes.
        assert_eq!(refreshes.advance(at(83.3), period), 2);
        // A stall starts over.
        assert_eq!(refreshes.advance(at(1083.3), period), 60);
        assert_eq!(refreshes.advance(at(1100.0), period), 1);
    }

    #[test]
    fn counts_what_the_screen_showed() {
        let mut count = FrameCount::default();
        for frame in [10, 11, 11, 13, 14, 14, 500, 501] {
            count.saw(frame, true);
        }
        // 11 again, 12 skipped, 14 again; 500 is a seek.
        assert_eq!(
            count.counts,
            FilmFrames {
                shown: 8,
                dropped: 1,
                repeated: 2,
                missed: 0,
            }
        );
        // Paused, the same frame is no repeat.
        count.saw(501, false);
        assert_eq!(count.counts.repeated, 2);
    }
}
