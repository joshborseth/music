//! How large each scene is drawn, so frames keep coming on time.
//!
//! Each scene has its own size, because Silk costs a fraction of what
//! Halo does. A scene whose frames come late shrinks within a second or
//! two. A scene that keeps time grows a step after a while, but it never
//! goes straight back to a size that already failed: that size is tried
//! again only after minutes of clean frames, and each failure doubles the
//! wait. So a TV settles on the largest size each scene can hold, instead
//! of climbing back into a stutter every few seconds.
//!
//! Under the smallest size there is one more step: the scene is drawn every
//! other frame (30 a second) while the screen and the app's words keep 60.
//!
//! A scene is also too large when its frames are merely slow: a GPU that
//! needs 20 ms a frame gives a steady 50 a second, no single frame late
//! enough to count, while the TV shows every fifth frame twice (a judder).
//! A steady 60 at a smaller size looks better than more pixels at 50, so
//! slow seconds shrink a scene too, down to `SLOW_SMALLEST` at most. Each
//! such step must make frames quicker; when it doesn't (a 50 Hz screen, or
//! the time going on the CPU), the scene goes back up and slowness no longer
//! shrinks it.
//!
//! The size each scene settles on is kept on the TV (`remembered`), so the
//! app starts each scene there next time instead of stuttering down to it
//! again; the size above it waits as one that failed does.
//!
//! Frames are only counted while a scene shows alone; see `Renderer::pace`.
//! They are judged against the screen's own refresh (`display.rs`): 60 Hz
//! unless the TV says otherwise.

/// Sizes to step through, from full down.
pub const SCALES: [f32; 7] = [1.0, 0.85, 0.72, 0.6, 0.5, 0.42, 0.35];
/// The last step: the smallest size, drawn every other frame.
const HALF_RATE: usize = SCALES.len();
/// Where every scene starts.
const START: usize = 1;
/// A frame that took longer than this many refreshes (a refresh and a
/// half): a stutter.
pub const LATE_REFRESHES: f32 = 1.5;
/// Frames are judged a second at a time.
const WINDOW: f32 = 1.0;
/// A second with at least this many late frames, and this share of them,
/// is bad. Two bad seconds in a row shrink the scene a step.
const BAD_LATE: u32 = 3;
const BAD_SHARE: f32 = 0.05;
const BAD_RUN: u32 = 2;
/// A second where this share came late shrinks it at once...
const VERY_BAD_SHARE: f32 = 0.25;
/// ...and two steps when most frames came late.
const MOSTLY_LATE: f32 = 0.6;
/// Seconds a new size is left to settle before it is judged: a resize
/// itself costs a frame or two.
const SETTLE: f32 = 1.5;
/// Clean seconds before a scene tries a size that never failed...
const GROW_AFTER: f32 = 10.0;
/// ...and before it tries again one that did, the first time. Each failure
/// doubles the wait, up to the longest.
const RETRY_AFTER: f32 = 180.0;
const RETRY_LONGEST: f32 = 1800.0;
/// A second with fewer frames than this share of the refresh rate is slow
/// (56 on a 60 Hz screen): bad, as a second with late frames is, though
/// only ever a step at a time.
const SLOW_SHARE: f32 = 0.94;
/// Slowness shrinks a scene to this step (0.6 of full size) at most:
/// smaller, the picture gets too soft for the frames it would win.
const SLOW_SMALLEST: usize = 3;
/// A step down for slowness must make frames at least this much quicker.
const SLOW_GAIN: f32 = 0.03;

/// What changed after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Shrank,
    Grew,
    /// A step down for slowness made frames no quicker: back up a step.
    Back,
}

/// A scene's frames since the last report (`Sizing::take_seen`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub frames: u32,
    pub seconds: f32,
    pub late: u32,
}

/// One scene's size.
#[derive(Debug, Clone)]
pub struct Sizing {
    /// An index into `SCALES`, or `HALF_RATE`.
    step: usize,
    /// Clean seconds each step needs before it is tried again; 0 for a
    /// step that never failed.
    wait: [f32; HALF_RATE + 1],
    /// Clean seconds at this step.
    clean: f32,
    settle: f32,
    window: f32,
    frames: u32,
    late: u32,
    bad_run: u32,
    /// Slowness shrinks the scene only from steps above (larger than) this.
    slow_limit: usize,
    /// After a step down for slowness: the step it came from, and the
    /// seconds a frame took there, to see whether the step helped.
    trial: Option<(usize, f32)>,
    /// Whether the scene has shown at all, for the report.
    shown: bool,
    seen: Seen,
}

impl Default for Sizing {
    fn default() -> Self {
        Self {
            step: START,
            wait: [0.0; HALF_RATE + 1],
            clean: 0.0,
            settle: 0.0,
            window: 0.0,
            frames: 0,
            late: 0,
            bad_run: 0,
            slow_limit: SLOW_SMALLEST,
            trial: None,
            shown: false,
            seen: Seen::default(),
        }
    }
}

impl Sizing {
    /// The scene's size, as a share of the full size.
    pub fn scale(&self) -> f32 {
        SCALES[self.step.min(SCALES.len() - 1)]
    }

    /// True when the scene is drawn every other frame.
    pub fn half_rate(&self) -> bool {
        self.step == HALF_RATE
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Start at a step this TV settled on before. The step above it waits
    /// as one that failed, so a scene doesn't climb straight back into the
    /// stutter that took it there; one that has since become cheaper still
    /// grows, after minutes.
    pub fn resume(&mut self, step: usize) {
        let step = step.min(HALF_RATE);
        *self = Self::default();
        self.step = step;
        if step > 0 {
            self.wait[step - 1] = RETRY_AFTER;
        }
    }

    /// This scene's frames since the last call, for the report.
    pub fn take_seen(&mut self) -> Seen {
        std::mem::take(&mut self.seen)
    }

    /// Count a frame of this scene alone that took `dt` seconds, on a
    /// screen refreshing every `period` seconds.
    pub fn frame(&mut self, dt: f32, period: f32) -> Option<Change> {
        let late_after = LATE_REFRESHES * period;
        self.shown = true;
        self.seen.frames += 1;
        self.seen.seconds += dt;
        if dt > late_after {
            self.seen.late += 1;
        }
        if self.settle > 0.0 {
            self.settle -= dt;
            return None;
        }
        self.window += dt;
        self.frames += 1;
        if dt > late_after {
            self.late += 1;
        }
        if self.window < WINDOW {
            return None;
        }
        let seconds = self.window;
        let frames = self.frames.max(1) as f32;
        let share = self.late as f32 / frames;
        let late = self.late >= BAD_LATE && share >= BAD_SHARE;
        self.window = 0.0;
        self.frames = 0;
        self.late = 0;
        // The first second after a step down for slowness: if frames came
        // no quicker, the time goes elsewhere, and smaller only loses
        // pixels. Back up, and slowness shrinks it no more.
        let per_frame = seconds / frames;
        if let Some((from, before)) = self.trial.take()
            && per_frame > before * (1.0 - SLOW_GAIN)
        {
            self.slow_limit = from;
            self.step = from;
            self.settled();
            return Some(Change::Back);
        }
        let slow = frames / seconds < SLOW_SHARE / period && self.step < self.slow_limit;
        if late || slow {
            self.clean = 0.0;
            self.bad_run += 1;
            if late && (share >= VERY_BAD_SHARE || self.bad_run >= BAD_RUN) {
                return self.shrink(if share >= MOSTLY_LATE { 2 } else { 1 });
            }
            if self.bad_run >= BAD_RUN {
                let from = self.step;
                let change = self.shrink(1);
                self.trial = Some((from, per_frame));
                return change;
            }
            return None;
        }
        self.bad_run = 0;
        self.clean += seconds;
        let up = self.step.checked_sub(1)?;
        let need = if self.wait[up] > 0.0 {
            self.wait[up]
        } else {
            GROW_AFTER
        };
        if self.clean < need {
            return None;
        }
        self.step = up;
        self.settled();
        Some(Change::Grew)
    }

    fn shrink(&mut self, steps: usize) -> Option<Change> {
        // The size that failed waits longer before it is tried again.
        let wait = &mut self.wait[self.step];
        *wait = if *wait > 0.0 {
            (*wait * 2.0).min(RETRY_LONGEST)
        } else {
            RETRY_AFTER
        };
        let from = self.step;
        self.step = (self.step + steps).min(HALF_RATE);
        self.settled();
        (self.step != from).then_some(Change::Shrank)
    }

    fn settled(&mut self) {
        self.settle = SETTLE;
        self.clean = 0.0;
        self.bad_run = 0;
        self.window = 0.0;
        self.frames = 0;
        self.late = 0;
    }
}

/// Each scene's step as a line, `name step`, for `remembered`.
pub fn remember<'a>(sizes: impl IntoIterator<Item = (&'a str, &'a Sizing)>) -> String {
    sizes
        .into_iter()
        .map(|(name, sizing)| format!("{name} {}\n", sizing.step))
        .collect()
}

/// The step `remember` kept for the scene called `name`, if any.
pub fn remembered(text: &str, name: &str) -> Option<usize> {
    text.lines().find_map(|line| {
        let (scene, step) = line.trim().rsplit_once(' ')?;
        (scene == name).then(|| step.parse().ok()).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON_TIME: f32 = 1.0 / 60.0;
    const DROPPED: f32 = 2.0 / 60.0;

    /// Run `seconds` of frames, `late_every`-th one late (0: none).
    fn run(sizing: &mut Sizing, seconds: f32, late_every: u32) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut time = 0.0;
        let mut count = 0;
        while time < seconds {
            count += 1;
            let dt = if late_every > 0 && count % late_every == 0 {
                DROPPED
            } else {
                ON_TIME
            };
            time += dt;
            changes.extend(sizing.frame(dt, ON_TIME));
        }
        changes
    }

    /// A made-up TV that holds 60 at `holds` (a step) and smaller, and
    /// drops every other frame at bigger sizes. Returns each step it
    /// visited, one per second.
    fn on_tv(sizing: &mut Sizing, holds: usize, seconds: u32) -> Vec<usize> {
        let mut steps = Vec::new();
        for _ in 0..seconds {
            let late_every = if sizing.step < holds { 2 } else { 0 };
            run(sizing, 1.0, late_every);
            steps.push(sizing.step);
        }
        steps
    }

    #[test]
    fn late_frames_shrink_the_scene_quickly() {
        let mut sizing = Sizing::default();
        let changes = run(&mut sizing, 2.5, 2);
        assert_eq!(changes.first(), Some(&Change::Shrank));
        assert!(sizing.scale() < SCALES[START]);
    }

    #[test]
    fn a_lone_hitch_changes_nothing() {
        let mut sizing = Sizing::default();
        let mut changes = run(&mut sizing, 5.0, 0);
        changes.extend(sizing.frame(0.1, ON_TIME));
        changes.extend(run(&mut sizing, 3.0, 0));
        assert!(changes.is_empty(), "{changes:?}");
        assert_eq!(sizing.step, START);
    }

    #[test]
    fn a_scene_that_keeps_time_grows() {
        let mut sizing = Sizing::default();
        assert_eq!(run(&mut sizing, 12.0, 0), vec![Change::Grew]);
        assert_eq!(sizing.scale(), 1.0);
    }

    #[test]
    fn it_settles_instead_of_climbing_back_into_a_stutter() {
        // This TV holds step 3; bigger sizes drop half the frames.
        let mut sizing = Sizing::default();
        let steps = on_tv(&mut sizing, 3, 600);
        // It finds step 3 within a few seconds...
        let found = steps.iter().position(|step| *step == 3).expect("settles");
        assert!(found < 10, "{steps:?}");
        // ...and over ten minutes tries a bigger size again only a few
        // times, waiting longer each time.
        let tries = steps.windows(2).filter(|pair| pair[1] < pair[0]).count();
        assert!(tries <= 3, "tried {tries} times: {steps:?}");
        let at_three = steps[found..].iter().filter(|step| **step == 3).count();
        assert!(at_three as f32 > (steps.len() - found) as f32 * 0.97);
    }

    #[test]
    fn it_still_grows_into_sizes_that_never_failed() {
        let mut sizing = Sizing::default();
        // Very slow at first: it drops two steps at once...
        run(&mut sizing, 1.2, 1);
        assert_eq!(sizing.step, START + 2);
        // ...then holds time, so it grows back into the untried size between.
        run(&mut sizing, 13.0, 0);
        assert_eq!(sizing.step, START + 1);
        // The size that failed waits minutes, not seconds.
        run(&mut sizing, 60.0, 0);
        assert_eq!(sizing.step, START + 1);
        run(&mut sizing, 125.0, 0);
        assert_eq!(sizing.step, START);
    }

    /// Run `seconds` of frames each `dt` long.
    fn steady(sizing: &mut Sizing, seconds: f32, dt: f32) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut time = 0.0;
        while time < seconds {
            time += dt;
            changes.extend(sizing.frame(dt, ON_TIME));
        }
        changes
    }

    #[test]
    fn steady_slow_frames_shrink_it_until_it_keeps_60() {
        // A GPU-bound TV: 7 ms a frame whatever the size, and 13 ms for
        // the scene at 85%, less as it shrinks; never quicker than 60 Hz.
        // At 85% that is 20 ms a frame, none late enough to count.
        let mut sizing = Sizing::default();
        let mut changes = Vec::new();
        for _ in 0..120 {
            let pixels = (sizing.scale() / SCALES[START]).powi(2);
            let dt = (0.007 + 0.013 * pixels).max(ON_TIME);
            changes.extend(steady(&mut sizing, 1.0, dt));
        }
        // 72% keeps 60; 100% was never tried, as 85% was slow from the
        // start, and 85% waits minutes before it is tried again.
        assert_eq!(changes, [Change::Shrank]);
        assert_eq!(sizing.step, START + 1);
        assert_eq!(sizing.slow_limit, SLOW_SMALLEST);
    }

    #[test]
    fn slowness_never_shrinks_it_below_its_smallest_or_to_half_rate() {
        let mut sizing = Sizing::default();
        // Each step quicker than the last, but never 60.
        for _ in 0..120 {
            let dt = 0.024 - 0.001 * sizing.step as f32;
            steady(&mut sizing, 1.0, dt);
        }
        assert_eq!(sizing.step, SLOW_SMALLEST);
        assert!(!sizing.half_rate());
    }

    #[test]
    fn a_50_hz_screen_tries_each_smaller_size_once_and_comes_back() {
        // Every frame takes 20 ms whatever the size: smaller never helps.
        let mut sizing = Sizing::default();
        let mut changes = Vec::new();
        for _ in 0..600 {
            changes.extend(steady(&mut sizing, 1.0, 0.02));
        }
        // A step down that didn't help, back; it grows as a scene that
        // keeps time does, and the same once more at full size; then
        // nothing in ten minutes.
        use Change::*;
        assert_eq!(changes, [Shrank, Back, Grew, Shrank, Back]);
        assert_eq!(sizing.scale(), 1.0);
    }

    #[test]
    fn a_50_hz_screen_that_keeps_its_refresh_is_left_alone() {
        // Told its refresh rate, a 50 Hz TV keeping 50 is neither slow nor
        // late, and the scene grows as one keeping time does.
        let mut sizing = Sizing::default();
        let mut changes = Vec::new();
        let mut time = 0.0;
        while time < 60.0 {
            time += 0.02;
            changes.extend(sizing.frame(0.02, 0.02));
        }
        assert_eq!(changes, [Change::Grew]);
        // A frame of 25 ms there is not late (it would be at 60 Hz); one
        // of two refreshes is.
        sizing.frame(0.025, 0.02);
        sizing.frame(0.04, 0.02);
        assert_eq!(sizing.take_seen().late, 1);
    }

    #[test]
    fn the_report_counts_frames_and_starts_over() {
        let mut sizing = Sizing::default();
        steady(&mut sizing, 2.0, ON_TIME);
        sizing.frame(DROPPED, ON_TIME);
        let seen = sizing.take_seen();
        assert!((120..=122).contains(&seen.frames), "{seen:?}");
        assert_eq!(seen.late, 1);
        assert_eq!(sizing.take_seen(), Seen::default());
    }

    #[test]
    fn a_remembered_size_starts_there_and_waits_to_grow() {
        let mut sizing = Sizing::default();
        run(&mut sizing, 3.0, 1);
        let shrunk = sizing.step;
        assert!(shrunk > START);
        let text = remember([("Marble", &sizing), ("Swarm", &Sizing::default())]);
        assert_eq!(remembered(&text, "Marble"), Some(shrunk));
        assert_eq!(remembered(&text, "Swarm"), Some(START));
        assert_eq!(remembered(&text, "Nave"), None);
        assert_eq!(remembered("Marble x\n", "Marble"), None);
        let mut next = Sizing::default();
        next.resume(shrunk);
        assert_eq!(next.step, shrunk);
        // Clean frames don't take it straight back up...
        run(&mut next, 60.0, 0);
        assert_eq!(next.step, shrunk);
        // ...only after minutes.
        run(&mut next, 125.0, 0);
        assert_eq!(next.step, shrunk - 1);
        // A step past the ladder is its end.
        next.resume(99);
        assert!(next.half_rate());
    }

    #[test]
    fn the_last_resort_is_half_rate() {
        let mut sizing = Sizing::default();
        run(&mut sizing, 30.0, 1);
        assert!(sizing.half_rate());
        assert_eq!(sizing.scale(), SCALES[SCALES.len() - 1]);
    }
}
