//! The film PLAYER: a song's visuals as the server rendered them ahead
//! (`apps/server/src/film/`, made by `offline/`, the film renderer), played
//! on the TV in place of the live scenes, in time with the song.
//!
//! The server sends raw H.264 with no container, and an index of where
//! each frame's bytes start (`TvFilm::offsets`), so the TV needs no
//! demuxer. The film is served while it renders: the index grows, and the
//! UI asks for the new part about once a second (`FilmIndex::merge`). A
//! fetcher thread reads the stream a couple of seconds at a time with byte
//! ranges, only frames the index says are ready, for the film's own thread
//! (`android.rs`), which feeds Android's hardware decoder.
//!
//! The decoder plays onto a layer of its own under the app's window, which
//! the TV's video hardware shows without the GPU, the way it shows any
//! video. The film's thread wakes on each of the screen's refreshes and
//! fills the ones to come (`Slots`): the frame each shows is the next one
//! (`Pacer`), as long as `FilmClock`, the song's clock smoothed through
//! the jumps the play clock makes as it re-anchors, agrees within a frame
//! or so. `Schedule` says what to feed, so a pause holds the frame and a
//! seek restarts from the keyframe before it.
//!
//! The UI thread only decides what shows (`FilmShow`): the film once it is
//! in step at the song's position, and until then the cover, still, which
//! costs the TV nothing. The live scenes draw only for a song no film is
//! coming for. The window is clear while the film shows, and is drawn again
//! only when something on it changes.
//!
//! Everything but the decoder is here, without Android, so the tests drive
//! it on the host.

// Only Android has a decoder to drive; elsewhere the logic is tested alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::catalog::{FilmStatus, StreamError, TvFilm};
use crate::view::PlayClock;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::{Player, prepare};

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

    /// Whether the film could start at `seconds` into the song now.
    pub fn may_start(&self, seconds: f64) -> bool {
        let view = self.index().view();
        view.may_show(
            ideal_frame(seconds, f64::from(view.fps)).max(0.0) as usize,
            false,
        )
    }
}

/// Frames fed to the decoder ahead of the one showing, so a frame is
/// always decoded before its turn: a fifth of a second at 60 fps.
pub(super) const AHEAD: usize = 12;
/// Frames the fetcher reads in one request: two seconds at 60 fps, about
/// 3.5 MB at the server's 14 Mbit/s cap. The first read after a seek is one
/// keyframe's worth (`keyframe_every`), so a start waits for less.
pub(super) const BATCH: usize = 120;
/// A film takes over with this many frames read past the one due: shown on
/// its first second alone, it froze until the next one came.
pub(super) const READ_AHEAD: usize = 60;
/// Frames that wait between the fetcher and the decoder: eight seconds at
/// 60 fps. The server's disk has gone two seconds without an answer, and
/// this is what plays on meanwhile.
pub(super) const WAITING: usize = 4 * BATCH;
/// Times in a row a read of the stream may fail before the film gives up.
pub(super) const FETCH_TRIES: u32 = 5;

/// The film's frame, fractional, for the song at `seconds`, half a frame
/// on, so the `Pacer`'s whole frames round to the nearest. A film's frame
/// `n` is the song at exactly `n / fps` (`offline/`).
pub(super) fn ideal_frame(seconds: f64, fps: f64) -> f64 {
    seconds * fps + 0.5
}
/// While a film renders, it starts once this many seconds of it are ready
/// beyond the song's position...
const START_SLOW: f64 = 10.0;
/// ...or this many, if the render runs this many times faster than real time.
const START_FAST: f64 = 2.0;
const FAST_RENDER: f64 = 1.5;
/// It gives way to the cover when playback comes this close to the render.
const FALL_BACK_AHEAD: f64 = 0.7;
/// The player starts this far ahead of the render's reach, so it is in
/// step by the time the film may show.
const PLAYER_AHEAD: f64 = 1.0;
/// Seconds a showing film may be out of step (a seek: the decoder catches
/// up from the keyframe) before the cover shows instead. Its last frame
/// holds meanwhile.
const HOLD_UNSYNCED: Duration = Duration::from_secs(1);
/// At a change of song, the last film's last frame holds this long at most
/// for the next song's film to come up in step; then the cover shows.
const LEAVING_HOLD: f32 = 1.0;
/// A jump of more frames than this is a seek, not a drop.
pub(super) const SEEK_FRAMES: usize = 30;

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
    /// The song's lyrics are drawn into it.
    pub lyrics: bool,
    /// How many frames the film will have, once its render has started.
    pub frames: Option<usize>,
    pub render_fps: Option<f64>,
    pub offsets: Vec<u64>,
    pub stream_path: String,
    /// A number of its own for each film, and a new one when the offsets are
    /// thrown away (a new render): a player started on another must start
    /// over.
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

/// The next `FilmIndex::generation`.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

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
            lyrics: false,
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
            self.generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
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
        self.lyrics = film.lyrics;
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
        ahead >= START_SLOW || (fast && ahead >= START_FAST)
    }

    /// Whether a player is worth starting at `frame`: the film may show
    /// soon.
    pub(super) fn near(&self, frame: usize) -> bool {
        self.complete || (self.status != FilmStatus::Queued && self.ahead(frame) >= PLAYER_AHEAD)
    }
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

    /// Whether the decoder has been given `frame`.
    pub(super) fn has_fed(&self, frame: usize) -> bool {
        self.fed > frame
    }

    /// Frames fed and not shown yet.
    pub(super) fn in_decoder(&self) -> usize {
        self.fed
            .saturating_sub(self.shown.map_or(self.start, |shown| shown + 1))
    }

    pub(super) fn fed(&mut self) {
        self.fed += 1;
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
/// keyframe's worth for the first two reads after a seek, `reads` so far),
/// never past the ready frames. `None` while the frame `from` isn't
/// rendered yet.
pub(super) fn next_read(from: usize, ready: usize, reads: u32, key_every: usize) -> Option<usize> {
    let batch = if reads < 2 {
        key_every.clamp(1, BATCH)
    } else {
        BATCH
    };
    (from < ready).then(|| (from + batch).min(ready))
}

/// Refreshes filled ahead of the one under way: the film's thread may be
/// held up this long, less one, before a frame comes late.
const REFRESHES_AHEAD: i64 = 4;
/// A gap of more refreshes than this is a stall, not frames to make up.
const MOST_REFRESHES: i64 = 60;

/// Which of the screen's refreshes have their frame. Each frame is stamped
/// with a time halfway between two refreshes, so that it shows at the
/// second of them however the screen's clock trembles, and never shares a
/// refresh with the next. Times are nanoseconds of the monotonic clock.
#[derive(Debug, Default, Clone)]
pub(super) struct Slots {
    /// The stamp of the last refresh filled.
    last: Option<i64>,
}

impl Slots {
    /// The next refresh to fill, as of the refresh that began at `refresh`:
    /// its stamp, and how many refreshes after the last one filled it
    /// comes (more than one when some went by unfilled). `None` once those
    /// ahead are all filled.
    pub(super) fn next(&mut self, refresh: i64, period: f64) -> Option<(i64, u32)> {
        let nanos = period * 1e9;
        // Counted from `refresh`: 1 is the first that can still be met.
        let after = self.last.map_or(1, |last| {
            ((last - refresh) as f64 / nanos - 0.5).round() as i64 + 1
        });
        let slot = after.max(1);
        if slot > REFRESHES_AHEAD {
            return None;
        }
        let at = refresh + ((slot as f64 + 0.5) * nanos) as i64;
        self.last = Some(at);
        Some((at, (slot - after + 1).min(MOST_REFRESHES) as u32))
    }

    /// Whether a frame stamped `at` can still be handed over in time.
    pub(super) fn in_time(at: i64, refresh: i64, period: f64) -> bool {
        (at - refresh) as f64 > period * 1e9
    }

    /// When a frame stamped `at` reaches the screen.
    pub(super) fn on_screen(at: i64, period: f64) -> i64 {
        at + (period * 0.5e9) as i64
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
}

/// How far the film's clock may be from the frame stepped to, in frames,
/// before a frame is repeated or dropped to mend it: a frame and a half
/// either side of the frame's middle (0.5), 25 ms, too little to see.
/// The first reading of the song's clock alone can be most of a frame off,
/// and mending that cost a repeated frame a second into each film.
const EARLIEST_LATEST: std::ops::Range<f64> = -1.0..2.0;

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
                } else if EARLIEST_LATEST.contains(&drift) {
                    step
                } else if (-2.0..3.0).contains(&drift) {
                    // Drifting: one frame mends it, and evenly.
                    if drift > 0.0 { step + 1 } else { last.max(step - 1) }
                } else {
                    // Far off: straight there, but never further back than
                    // the frame showing.
                    floor.max(last)
                }
            }
        };
        self.last = Some(chosen);
        chosen
    }
}

/// Refreshes in a row that went without their frame, the last one staying.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Stall {
    pub refreshes: u32,
    /// Where in the film it was, in seconds.
    pub at: f64,
    /// Frames the decoder had been given and not handed back.
    pub decoding: usize,
}

/// The film's frames as the screen was given them, between two reports.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FilmFrames {
    pub shown: u32,
    /// Frames left out to stay in time.
    pub dropped: u32,
    /// Refreshes that kept the last frame on purpose, the film being ahead.
    pub repeated: u32,
    /// Refreshes that went by unfilled, the film's thread asleep.
    pub overslept: u32,
    /// Refreshes whose frame was not decoded in time.
    pub undecoded: u32,
    /// Refreshes whose frame had not even come from the server.
    pub unread: u32,
    pub longest: Stall,
}

impl FilmFrames {
    fn add(&mut self, more: Self) {
        self.shown += more.shown;
        self.dropped += more.dropped;
        self.repeated += more.repeated;
        self.overslept += more.overslept;
        self.undecoded += more.undecoded;
        self.unread += more.unread;
        self.stalled(more.longest);
    }

    /// Keep the stall if it is the longest.
    pub(super) fn stalled(&mut self, stall: Stall) {
        if stall.refreshes > self.longest.refreshes {
            self.longest = stall;
        }
    }
}

/// What shows now, as `FilmShow::update` decides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Shows {
    /// The song's film, or the last song's last frame until it starts.
    Film,
    /// The cover, still: the song's film is on its way.
    #[default]
    Cover,
    /// The live scenes: no film is coming.
    Live,
}

/// The song the show is on, for its reports.
struct SongNow {
    entry_id: String,
    started: Instant,
    took_over: bool,
    fell_back: u32,
}

/// Reports from the film to the server's log: (level, line).
pub(super) type Lines = Vec<(log::Level, String)>;

/// The song and its film as they stand, for `FilmShow::update`.
pub(super) struct Scene<'a> {
    pub entry_id: &'a str,
    pub source: Option<&'a Arc<FilmSource>>,
    /// A film may come: the server hasn't said that none will.
    pub coming: bool,
    /// The song's position, once its clock runs.
    pub seconds: Option<f64>,
    pub playing: bool,
    /// The screen's seconds a refresh.
    pub period: f64,
}

/// The film's side of the visuals: its player, and when the film shows.
/// Lives on the UI thread.
#[derive(Default)]
pub(super) struct FilmShow {
    player: Option<Player>,
    /// The film is on the screen.
    showing: bool,
    /// The last song's film stays up while this song's comes: for so long.
    holding: Option<f32>,
    /// The film that failed to play this song.
    failed: Option<String>,
    song: Option<SongNow>,
    updated: Option<Instant>,
    frames: FilmFrames,
    /// When the counting of `frames` began, and how often it was told.
    counted: Option<Instant>,
    told: u32,
}

/// The first report of the film's frames comes this soon, the next later.
const FIRST_FRAMES_REPORT: Duration = Duration::from_secs(20);
const FRAMES_REPORT_EVERY: Duration = Duration::from_secs(300);

impl FilmShow {
    /// Decide what shows now, and give the player its film as songs and
    /// renders come and go. Called a few times a second, and each frame the
    /// live scenes draw.
    pub(super) fn update(&mut self, clock: &PlayClock, scene: &Scene, lines: &mut Lines) -> Shows {
        let now = Instant::now();
        let dt = self
            .updated
            .replace(now)
            .map_or(0.0, |last| (now - last).as_secs_f32());
        if self
            .song
            .as_ref()
            .is_none_or(|song| song.entry_id != scene.entry_id)
        {
            self.new_song(scene.entry_id, now, lines);
        }
        let source = scene.source.filter(|source| {
            self.failed
                .as_ref()
                .is_none_or(|failed| *failed != source.index().video_id)
        });
        let view = source.map(|source| {
            let index = source.index();
            (index.video_id.clone(), index.view())
        });
        // Where the film is due, once the song's clock runs.
        let due = scene.seconds.zip(view.as_ref()).map(|(seconds, (_, view))| {
            ideal_frame(seconds, f64::from(view.fps)).max(0.0) as usize
        });

        // Give the player the film once it is near.
        if let (Some(source), Some((video_id, view)), Some(due)) = (source, &view, due)
            && view.near(due)
            && self
                .player
                .as_ref()
                .is_none_or(|player| !player.plays(video_id, scene.entry_id, view.generation))
        {
            log::info!(
                "visuals: playing the film of {video_id} ({}, {} of {} frames ready)",
                view.status_name(),
                view.ready,
                view.frames
                    .map_or("?".to_owned(), |frames| frames.to_string())
            );
            if let Err(error) = self.give(clock, source, scene.entry_id) {
                lines.push((
                    log::Level::Warn,
                    format!("visuals: no film for {video_id}: {error}"),
                ));
                self.failed = Some(video_id.clone());
            }
        }
        if let Some((video_id, error)) = self.player.as_ref().and_then(|player| {
            let video_id = view.as_ref().map(|(video_id, _)| video_id.clone())?;
            Some((video_id, player.failure()?))
        }) {
            lines.push((
                log::Level::Warn,
                format!(
                    "visuals: the film of {video_id} stopped: {error}; live scenes for the rest \
                     of the song"
                ),
            ));
            self.failed = Some(video_id);
            if let Some(player) = &mut self.player {
                player.rest();
            }
        }
        let synced = self.player.as_ref().is_some_and(|player| {
            player.set_playing(scene.playing, scene.period);
            player.in_step()
                && view.as_ref().is_some_and(|(video_id, view)| {
                    player.plays(video_id, scene.entry_id, view.generation)
                })
        });
        self.count(now, lines);

        // Held over from the last song, this song's film isn't showing yet:
        // it must be as far ahead as any start. A song whose clock hasn't
        // started changes nothing.
        let shown = self.showing && self.holding.is_none();
        let wanted = match (&view, due) {
            (Some((_, view)), Some(due)) => view.may_show(due, shown),
            (Some(_), None) => shown,
            _ => false,
        };
        let seconds = scene.seconds.unwrap_or(0.0);
        let song = self.song.as_mut().expect("set above");
        let live = self.failed.is_some() || !scene.coming;

        if !shown && wanted && synced {
            let how = if self.holding.is_some() {
                "cut from the last song's film"
            } else {
                "from its cover"
            };
            self.holding = None;
            self.showing = true;
            // Count what is seen, not how it got going behind the cover.
            self.frames = FilmFrames::default();
            self.counted = Some(now);
            self.told = 0;
            if !song.took_over {
                song.took_over = true;
                let after = now - song.started;
                lines.push((
                    log::Level::Info,
                    took_over_line(view.as_ref(), seconds, after, how),
                ));
            }
        } else if let Some(held) = &mut self.holding {
            // The last song's frame holds for this song's film, briefly.
            *held += dt;
            if live || *held > LEAVING_HOLD {
                self.holding = None;
                self.showing = false;
            }
        } else if shown {
            // The player's own count: this runs a few times a second, and
            // one late refresh must not look like the time between two runs.
            let unsynced = match &self.player {
                Some(player) if !synced => player.out_of_step(),
                _ => Duration::ZERO,
            };
            let why = if !wanted {
                Some("playback came too close to the render")
            } else if unsynced > HOLD_UNSYNCED {
                Some("the picture fell out of step")
            } else {
                None
            };
            if let Some(why) = why {
                self.showing = false;
                song.fell_back += 1;
                if song.fell_back <= 3 {
                    let ready = view.as_ref().map_or(0.0, |(_, view)| {
                        view.ready as f64 / f64::from(view.fps.max(1))
                    });
                    lines.push((
                        log::Level::Info,
                        format!(
                            "visuals: the cover again at {seconds:.1} s: {why} \
                             ({ready:.1} s of film ready)"
                        ),
                    ));
                }
            }
        }
        // With nothing of the film on the screen and none near, its decoder
        // and its layer can go.
        if !self.showing
            && !view
                .as_ref()
                .zip(due)
                .is_some_and(|((_, view), due)| view.near(due))
            && let Some(player) = &mut self.player
        {
            player.rest();
        }
        match (self.showing, live) {
            (true, _) => Shows::Film,
            (false, false) => Shows::Cover,
            (false, true) => Shows::Live,
        }
    }

    /// Give the player a film to play, making the player the first time.
    fn give(
        &mut self,
        clock: &PlayClock,
        source: &Arc<FilmSource>,
        entry_id: &str,
    ) -> Result<(), String> {
        let player = match &mut self.player {
            Some(player) => player,
            none => none.insert(Player::new(clock)?),
        };
        player.play(source, entry_id)
    }

    /// Count what the screen was given, and say so now and then.
    fn count(&mut self, now: Instant, lines: &mut Lines) {
        if let Some(player) = &self.player {
            self.frames.add(player.take_frames());
        }
        if self.frames.shown == 0 {
            self.counted = None;
            return;
        }
        let since = *self.counted.get_or_insert(now);
        let every = if self.told == 0 {
            FIRST_FRAMES_REPORT
        } else {
            FRAMES_REPORT_EVERY
        };
        if now - since >= every {
            self.report(now, lines);
        }
    }

    /// Say how the frames counted so far went, and count anew.
    fn report(&mut self, now: Instant, lines: &mut Lines) {
        let Some(since) = self.counted.replace(now) else {
            return;
        };
        let FilmFrames {
            shown,
            dropped,
            repeated,
            overslept,
            undecoded,
            unread,
            longest,
        } = std::mem::take(&mut self.frames);
        self.told += 1;
        // One or two go by unseen; more in a row is a hitch.
        let longest = if longest.refreshes > 2 {
            format!(
                ", {} in a row {:.1} s into it ({} frames in the decoder)",
                longest.refreshes, longest.at, longest.decoding
            )
        } else {
            String::new()
        };
        lines.push((
            log::Level::Info,
            format!(
                "visuals: film {shown} frames shown in {:.0} s; {} refreshes missed ({overslept} \
                 overslept, {undecoded} not decoded, {unread} not read){longest}, {dropped} frames \
                 dropped, {repeated} repeated",
                (now - since).as_secs_f64(),
                overslept + undecoded + unread
            ),
        ));
    }

    /// Stop everything (the visuals stop).
    pub(super) fn stop(&mut self) {
        if let Some(player) = &mut self.player {
            player.rest();
        }
        self.showing = false;
        self.holding = None;
        self.song = None;
        self.updated = None;
        self.counted = None;
        self.frames = FilmFrames::default();
    }

    fn new_song(&mut self, entry_id: &str, now: Instant, lines: &mut Lines) {
        // How the last song's film went, if there was much of it.
        if self
            .counted
            .is_some_and(|since| now - since >= FIRST_FRAMES_REPORT)
        {
            self.report(now, lines);
        }
        // The film showing holds its last frame over the change.
        self.holding = self.showing.then_some(0.0);
        self.failed = None;
        self.song = Some(SongNow {
            entry_id: entry_id.to_owned(),
            started: now,
            took_over: false,
            fell_back: 0,
        });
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
    after: Duration,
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
    pub fn new(_clock: &PlayClock) -> Result<Self, String> {
        Err("no video decoder on this platform".into())
    }

    pub fn play(&mut self, _source: &Arc<FilmSource>, _entry_id: &str) -> Result<(), String> {
        unreachable!("no player is made here")
    }

    pub fn rest(&mut self) {}

    pub fn plays(&self, _video_id: &str, _entry_id: &str, _generation: u64) -> bool {
        false
    }

    pub fn set_playing(&self, _playing: bool, _period: f64) {}

    pub fn in_step(&self) -> bool {
        false
    }

    pub fn out_of_step(&self) -> Duration {
        Duration::ZERO
    }

    pub fn failure(&self) -> Option<String> {
        None
    }

    pub fn take_frames(&self) -> FilmFrames {
        FilmFrames::default()
    }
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

        /// As the player does: what comes before `target` is dropped
        /// unseen, and what comes after it is held.
        fn release(&mut self, target: usize) {
            while let Some(frame) = self.held.take().or_else(|| self.decoded.pop_front()) {
                if frame < target {
                    self.dropped.push(frame);
                    continue;
                }
                if frame == target {
                    self.schedule.showed(frame);
                    self.shown.push(frame);
                } else {
                    self.held = Some(frame);
                }
                break;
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
        assert_eq!(run.dropped, (2460..2468).collect::<Vec<_>>());
        assert_eq!(run.shown, vec![2468]);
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
        assert_eq!(next_read(120, 1000, 0, 60), Some(180));
        assert_eq!(next_read(180, 1000, 2, 60), Some(300));
        // Never past the ready frames, and nothing while there are none.
        assert_eq!(next_read(900, 950, 2, 60), Some(950));
        assert_eq!(next_read(950, 950, 2, 60), None);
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
            lyrics: false,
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
        let replaced = index.generation;
        assert_ne!(replaced, generation);
        assert_eq!(index.ready(), 320);
        assert!(!index.stale);
        // The stream answering 404 marks it stale the same way.
        index.stale = true;
        assert_eq!(index.ask_from(), 0);
        let again = answer(FilmStatus::Ready, "r2", 0, 600, Some(600));
        assert_eq!(index.merge(&again), Merged::Replaced);
        assert!(![generation, replaced].contains(&index.generation));
        // Back to the queue (its render stopped): no frames at all.
        let queued = answer(FilmStatus::Queued, "", 0, 0, None);
        assert_eq!(index.merge(&queued), Merged::Replaced);
        assert_eq!(index.ready(), 0);
    }

    #[test]
    fn a_film_may_start_where_enough_of_it_is_ready() {
        let film = |answer: &TvFilm| {
            FilmSource::new(
                FilmIndex::new(answer).expect("first"),
                Arc::new(|_, _, _| Ok(Vec::new())),
            )
        };
        let queued = film(&answer(FilmStatus::Queued, "", 0, 0, None));
        assert!(!queued.may_start(0.0));
        // Ten seconds are there, from a render three times real time.
        let rendering = film(&answer(FilmStatus::Rendering, "r1", 0, 600, Some(6000)));
        assert!(rendering.may_start(5.0));
        assert!(!rendering.may_start(9.0));
        let ready = film(&answer(FilmStatus::Ready, "r1", 0, 6000, Some(6000)));
        assert!(ready.may_start(99.0));
        // Two films of one song are told apart: with lyrics, and without.
        assert_ne!(rendering.index().generation, ready.index().generation);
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
    fn the_film_starts_well_ahead_and_gives_way_close() {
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
        // A fast one (at least 1.5 × 60 fps): two.
        let fast = Some(90.0);
        assert!(!view(FilmStatus::Rendering, s(1.9), fast).may_show(at, false));
        assert!(view(FilmStatus::Rendering, s(2.0), fast).may_show(at, false));
        assert!(!view(FilmStatus::Rendering, s(2.0), Some(89.0)).may_show(at, false));
        // Once showing, it stays until playback is close to the render.
        assert!(view(FilmStatus::Rendering, s(0.8), slow).may_show(at, true));
        assert!(!view(FilmStatus::Rendering, s(0.6), slow).may_show(at, true));
        // Past the render (a seek ahead): no.
        assert!(!view(FilmStatus::Rendering, s(0.0) - 600, fast).may_show(at, true));
        // The player starts a second before the render's reach.
        assert!(view(FilmStatus::Rendering, s(1.0), slow).near(at));
        assert!(!view(FilmStatus::Rendering, s(0.9), slow).near(at));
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
        assert!(steps.iter().all(|step| *step == 1), "{}", uneven(&steps));
    }

    #[test]
    fn the_pacer_drops_or_repeats_only_on_real_drift() {
        let mut pacer = Pacer::default();
        // A clock 1% fast against the screen: a frame dropped now and then.
        let fast: Vec<usize> = (0..600)
            .map(|refresh| pacer.next(refresh as f64 * 1.01, 1.0))
            .collect();
        let dropped: usize = fast.windows(2).map(|pair| pair[1] - pair[0] - 1).sum();
        assert!((4..=7).contains(&dropped), "{dropped}");
        // 1% slow: one repeated now and then, never one shown early.
        let mut pacer = Pacer::default();
        let slow: Vec<usize> = (0..600)
            .map(|refresh| pacer.next(refresh as f64 * 0.99, 1.0))
            .collect();
        let repeated = slow.windows(2).filter(|pair| pair[0] == pair[1]).count();
        assert!((4..=7).contains(&repeated), "{repeated}");
        for (refresh, frame) in slow.iter().enumerate() {
            assert!(*frame as f64 <= refresh as f64 * 0.99 + 1.0);
        }
        // A pause holds the frame, give or take the one after.
        let mut pacer = Pacer::default();
        pacer.next(500.2, 1.0);
        let held: Vec<usize> = (0..30).map(|_| pacer.next(500.2, 1.0)).collect();
        assert!(held[0] <= 501, "{held:?}");
        assert!(held.iter().all(|frame| *frame == held[0]), "{held:?}");
        // A seek either way goes straight there.
        assert_eq!(pacer.next(2000.7, 1.0), 2000);
        assert_eq!(pacer.next(10.0, 1.0), 10);
        assert_eq!(pacer.next(11.0, 1.0), 11);
    }

    /// The film's thread on a screen of `hz`, held up for `stall.1`
    /// refreshes every `stall.0` (0: never); the song's clock is set again
    /// from the audio every half second, off by up to 12 ms each time.
    /// Returns the frame each refresh of `seconds` shows.
    fn play(seconds: f64, hz: f64, stall: (usize, usize)) -> Vec<usize> {
        let period = 1.0 / hz;
        let nanos = |refresh: usize| 1_000_000_000 + (refresh as f64 * period * 1e9) as i64;
        let mut slots = Slots::default();
        let mut clock = FilmClock::default();
        let mut pacer = Pacer::default();
        let refreshes = (seconds * hz) as usize;
        let mut screen: Vec<Option<usize>> = vec![None; refreshes + 8];
        let noise = [0.012, -0.008, 0.003, -0.012, 0.007, -0.002, 0.010];
        let mut refresh = 0;
        while refresh < refreshes {
            refresh += 1;
            if stall.0 > 0 && refresh % stall.0 == 0 {
                refresh += stall.1;
            }
            // Android's word of when a refresh began trembles a little.
            let began = nanos(refresh) + [0, 90_000, -70_000, 40_000][refresh % 4];
            while let Some((at, elapsed)) = slots.next(began, period) {
                assert!(Slots::in_time(at, began, period));
                let shows = (Slots::on_screen(at, period) - 1_000_000_000) as f64 / 1e9;
                let song = 30.0 + shows + noise[(shows * 2.0) as usize % noise.len()];
                let seconds = clock.tick(elapsed, period, Some(song), true).unwrap();
                let expected = f64::from(elapsed) * period * 60.0;
                let frame = pacer.next(ideal_frame(seconds, 60.0), expected);
                // Which refresh the stamp falls before.
                let shown = ((at - 1_000_000_000) as f64 / 1e9 / period).ceil() as usize;
                if let Some(slot) = screen.get_mut(shown) {
                    assert_eq!(*slot, None, "two frames for one refresh");
                    *slot = Some(frame);
                }
            }
        }
        // A refresh without a frame of its own keeps the last.
        let mut last = 0;
        screen
            .into_iter()
            .take(refreshes)
            .map(|frame| {
                last = frame.unwrap_or(last);
                last
            })
            .collect()
    }

    /// Where the steps aren't 1, for a test's message.
    fn uneven(steps: &[usize]) -> String {
        let uneven = steps.iter().enumerate().filter(|(_, step)| **step != 1);
        format!("{:?}", uneven.take(12).collect::<Vec<_>>())
    }

    fn steps(frames: &[usize]) -> Vec<usize> {
        frames.windows(2).map(|pair| pair[1] - pair[0]).collect()
    }

    #[test]
    fn a_locked_screen_shows_every_frame_once_through_the_clocks_jitter() {
        let frames = play(60.0, 60.0, (0, 0));
        let steps = steps(&frames[60..]);
        assert!(steps.iter().all(|step| *step == 1), "{}", uneven(&steps));
        // In time with the song: refresh 1800 is 30 s in, the song at 60.
        assert!(frames[1800].abs_diff(3600) <= 1, "{}", frames[1800]);
    }

    #[test]
    fn a_short_stall_of_the_films_thread_costs_no_frame() {
        // Held up for two refreshes, twice a second: those were filled.
        let steps = steps(&play(30.0, 60.0, (30, 2))[60..]);
        assert!(steps.iter().all(|step| *step == 1), "{}", uneven(&steps));
    }

    #[test]
    fn a_long_stall_skips_frames_and_stays_in_time() {
        let frames = play(30.0, 60.0, (300, 9));
        // The frames it couldn't hand over are left out, none shown twice
        // over for them later.
        assert!(frames[1500].abs_diff(30 * 60 + 1500) <= 1, "{}", frames[1500]);
        let late = steps(&frames[60..]).iter().filter(|step| **step > 1).count();
        assert!((3..=6).contains(&late), "{late}");
    }

    #[test]
    fn a_50_hz_screen_drops_every_sixth_frame_evenly() {
        let steps = steps(&play(30.0, 50.0, (0, 0))[50..]);
        assert!(steps.iter().all(|step| (1..=2).contains(step)), "{}", uneven(&steps));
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

    fn scene<'a>(source: Option<&'a Arc<FilmSource>>, coming: bool) -> Scene<'a> {
        Scene {
            entry_id: "e1",
            source,
            coming,
            seconds: Some(2.0),
            playing: true,
            period: 1.0 / 60.0,
        }
    }

    #[test]
    fn a_film_that_cannot_play_here_leaves_the_live_scenes() {
        // No decoder off Android: the show says so once and goes on live.
        let index = FilmIndex::new(&answer(FilmStatus::Ready, "r1", 0, 600, Some(600)));
        let source = Arc::new(FilmSource::new(
            index.expect("a first answer"),
            Arc::new(|_, _, _| Err(StreamError::Gone)),
        ));
        let mut show = FilmShow::default();
        let mut lines = Lines::new();
        let clock = PlayClock::default();
        for _ in 0..3 {
            let shows = show.update(&clock, &scene(Some(&source), true), &mut lines);
            assert_eq!(shows, Shows::Live);
        }
        assert_eq!(lines.len(), 1, "{lines:?}");
    }

    #[test]
    fn the_cover_shows_while_a_film_may_come_and_the_scenes_when_none_will() {
        let mut show = FilmShow::default();
        let mut lines = Lines::new();
        let clock = PlayClock::default();
        // No answer yet, then a film waiting for its render: the cover.
        assert_eq!(show.update(&clock, &scene(None, true), &mut lines), Shows::Cover);
        let queued = FilmIndex::new(&answer(FilmStatus::Queued, "", 0, 0, None));
        let source = Arc::new(FilmSource::new(
            queued.expect("a first answer"),
            Arc::new(|_, _, _| Err(StreamError::Gone)),
        ));
        let waiting = scene(Some(&source), true);
        assert_eq!(show.update(&clock, &waiting, &mut lines), Shows::Cover);
        // The server makes none.
        assert_eq!(show.update(&clock, &scene(None, false), &mut lines), Shows::Live);
        assert!(lines.is_empty(), "{lines:?}");
    }
}
