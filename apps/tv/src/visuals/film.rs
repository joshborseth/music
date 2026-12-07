//! The concert stage: a film of the song the server rendered in Blender
//! ahead of time (`apps/server/src/stage/`), played in time with the song.
//!
//! The server sends raw H.264 with no container, and an index of where
//! each frame's bytes start (`StageFilm::offsets`), so the TV needs no
//! demuxer. A fetcher thread reads the stream a couple of seconds at a
//! time with byte ranges, from the frame it needs, and a decoder thread
//! feeds Android's hardware decoder (`AMediaCodec`, `android.rs`), which
//! draws into a `SurfaceTexture`: the picture reaches the GPU as an
//! external texture without a copy. The UI thread says which frame the
//! song's clock is at; the decoder keeps a few frames ahead and shows each
//! one when the clock reaches it, so a pause holds the frame and a seek
//! restarts from the keyframe before it (one a second). `Schedule` is that
//! logic, without the decoder, so the tests drive it.

// Only Android has a decoder to drive; elsewhere the schedule is tested alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::Arc;

use crate::catalog::StageFilm;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::Player;

/// Reads bytes `start` up to `end` of the film's stream. Called on the
/// fetcher thread, so it may block.
pub type Fetch = Arc<dyn Fn(u64, u64) -> Result<Vec<u8>, String> + Send + Sync>;

/// A song's film and how to read it.
pub struct FilmSource {
    pub film: StageFilm,
    pub fetch: Fetch,
}

/// Frames fed to the decoder ahead of the one showing, so a frame is
/// always decoded before its time.
pub(super) const AHEAD: usize = 8;
/// Frames the fetcher reads in one request: two seconds.
pub(super) const BATCH: usize = 60;
/// Frames that wait between the fetcher and the decoder.
pub(super) const WAITING: usize = 2 * BATCH;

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
    pub(super) fn new(frames: usize, key_every: usize) -> Self {
        Self {
            frames,
            key_every: key_every.max(1),
            started: false,
            start: 0,
            fed: 0,
            shown: None,
        }
    }

        pub(super) fn frames(&self) -> usize {
        self.frames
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

/// The film's frame at `seconds` into the song: the last frame after its end.
pub(super) fn frame_at(seconds: f64, fps: u32, frames: usize) -> usize {
    let frame = (seconds.max(0.0) * f64::from(fps)).floor() as usize;
    frame.min(frames.saturating_sub(1))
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

/// Players for the platforms without a hardware decoder here: none.
#[cfg(not(target_os = "android"))]
pub struct Player;

#[cfg(not(target_os = "android"))]
impl Player {
    pub fn start(_gl: &glow::Context, _source: &FilmSource) -> Result<Self, String> {
        Err("no video decoder on this platform".into())
    }

    pub fn video_id(&self) -> &str {
        ""
    }

    pub fn set_target(&self, _frame: usize) {}

    pub fn frames(&self) -> usize {
        0
    }

    pub fn fps(&self) -> u32 {
        30
    }

    pub fn height(&self) -> u32 {
        0
    }

    pub fn failure(&self) -> Option<String> {
        None
    }

    pub fn texture(&self) -> glow::Texture {
        unreachable!("no player starts here")
    }

    pub fn latch(&mut self) -> Option<[f32; 16]> {
        None
    }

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
                schedule: Schedule::new(frames, 30),
                decoded: Default::default(),
                held: None,
                shown: Vec::new(),
                dropped: Vec::new(),
            }
        }

        fn step(&mut self, target: usize) {
            if self.schedule.needs_seek(target) {
                self.schedule.seek(target);
                self.decoded.clear();
                self.held = None;
            }
            while let Some(frame) = self.schedule.wants(target) {
                self.decoded.push_back(frame);
                self.schedule.fed();
            }
            loop {
                let Some(frame) = self.held.take().or_else(|| self.decoded.pop_front()) else {
                    break;
                };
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
        let mut run = Run::new(300);
        for target in 0..100 {
            run.step(target);
        }
        assert_eq!(run.shown, (0..100).collect::<Vec<_>>());
        assert!(run.dropped.is_empty());
        // A few frames ahead are fed, no more.
        assert_eq!(run.schedule.fed, 99 + AHEAD + 1);
    }

    #[test]
    fn a_pause_holds_the_frame() {
        let mut run = Run::new(300);
        for target in 0..40 {
            run.step(target);
        }
        for _ in 0..20 {
            run.step(39);
        }
        assert_eq!(run.shown.last(), Some(&39));
        assert_eq!(run.shown.len(), 40);
    }

    #[test]
    fn starting_mid_song_decodes_from_the_keyframe_and_shows_the_frame() {
        let mut run = Run::new(3000);
        run.step(1234);
        assert_eq!(run.schedule.start, 1230);
        assert_eq!(run.dropped, vec![1230, 1231, 1232]);
        assert_eq!(run.shown, vec![1233, 1234]);
    }

    #[test]
    fn a_seek_back_starts_over_and_a_seek_ahead_skips_ahead() {
        let mut run = Run::new(3000);
        for target in 600..620 {
            run.step(target);
        }
        run.step(100);
        assert_eq!(run.schedule.start, 90);
        assert_eq!(run.shown.last(), Some(&100));
        // Within the frames already fed: no seek.
        run.step(105);
        assert_eq!(run.schedule.start, 90);
        // Past the next keyframe: start there.
        run.step(500);
        assert_eq!(run.schedule.start, 480);
        assert_eq!(run.shown.last(), Some(&500));
    }

    #[test]
    fn the_end_holds_the_last_frame() {
        assert_eq!(frame_at(100.0, 30, 2700), 2699);
        assert_eq!(frame_at(-1.0, 30, 2700), 0);
        assert_eq!(frame_at(1.0, 30, 2700), 30);
        let mut run = Run::new(50);
        for target in 0..50 {
            run.step(target);
        }
        assert_eq!(run.schedule.fed, 50);
        assert_eq!(run.shown.last(), Some(&49));
    }

    #[test]
    fn timestamps_round_trip() {
        for frame in [0, 1, 29, 30, 5553] {
            assert_eq!(frame_of(micros_of(frame, 30), 30), frame);
        }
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
}
