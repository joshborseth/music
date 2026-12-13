//! A bench of the visuals on the TV's own GPU, run only when the server
//! asks (`POST /tv/bench`, which the TV hears while its visuals show; it
//! never wakes the TV). Nobody can measure the TV from Josh's dev box, and
//! the browser lab's bench (`visuals-lab`) ranks the scenes on a desktop
//! GPU, not on the TV's Mali.
//!
//! Each step draws one thing alone for a few seconds, the first part to
//! settle, and says how its frames came: as timed on the CPU, and, where
//! Android tells (`display.rs`), as the screen showed them and when the GPU
//! finished them. First the fixed costs every frame pays: the screen pass
//! and the UI alone; the same after one tiny pass elsewhere, as every live
//! frame has one, without and then with the screen's first pixels
//! discarded (`Renderer::discard_screen`: on a tiled GPU, whether that
//! saves writing the screen out an extra time); every shared pass with the
//! scene held still. Then each scene at a few fixed sizes. Meanwhile the
//! director, the sizing, and the film wait.

use super::director::SCENES;

/// The sizes each scene is drawn at, as a share of the full size.
pub(super) const SIZES: [f32; 3] = [1.0, 0.72, 0.5];
/// The size of the step with every shared pass and no scene.
const PASSES_SIZE: f32 = 0.72;
/// The seconds each step settles before it is measured.
const SETTLE: f32 = 0.75;
/// The seconds each step is measured, unless the server says.
pub const DEFAULT_SECONDS: f32 = 3.0;
/// The most a step may be measured.
const LONGEST: f32 = 10.0;

/// What a step draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Step {
    /// Only the screen pass, over whatever picture there is, then the UI.
    Present,
    /// The same, after one tiny pass into a texture first, with Skia's
    /// clear of the screen kept or `discarded`.
    Split {
        discarded: bool,
    },
    /// Every shared pass (the glow, `final`, the screen) at `PASSES_SIZE`,
    /// `scene` drawn once and held.
    Passes {
        scene: usize,
    },
    Scene {
        scene: usize,
        size: f32,
    },
}

impl Step {
    fn name(self) -> String {
        match self {
            Self::Present => "the screen pass and the UI alone".into(),
            Self::Split { discarded: false } => {
                "the same after a tiny pass elsewhere, the screen's clear kept".into()
            }
            Self::Split { discarded: true } => {
                "the same after a tiny pass elsewhere, the screen's clear discarded".into()
            }
            Self::Passes { .. } => format!(
                "every shared pass at {:.0}%, the scene held",
                PASSES_SIZE * 100.0
            ),
            Self::Scene { scene, size } => {
                format!("{} at {:.0}%", SCENES[scene].name, size * 100.0)
            }
        }
    }

    /// The size the scenes draw at in this step, if it draws them.
    pub(super) fn size(self) -> Option<f32> {
        match self {
            Self::Present | Self::Split { .. } => None,
            Self::Passes { .. } => Some(PASSES_SIZE),
            Self::Scene { size, .. } => Some(size),
        }
    }
}

/// What a frame of the bench does.
#[derive(Debug, Default)]
pub(super) struct Tick {
    /// The step to draw this frame; none once the bench is done.
    pub step: Option<Step>,
    /// Measuring starts with this frame: the screen's own count starts over.
    pub measuring_from_now: bool,
    /// A step ended: its line, to which the screen's own count is added.
    pub ended: Option<String>,
}

/// The bench under way.
#[derive(Debug)]
pub(super) struct Bench {
    steps: Vec<Step>,
    index: usize,
    seconds: f32,
    /// Seconds into this step.
    elapsed: f32,
    measuring: bool,
    frames: u32,
    measured: f32,
    late: u32,
    worst: f32,
    /// Seconds since it began.
    total: f32,
}

impl Bench {
    /// A bench measuring each step for `seconds`, of the scenes `drawable`
    /// says can draw now.
    pub(super) fn new(seconds: f32, drawable: impl Fn(usize) -> bool) -> Self {
        let scenes: Vec<usize> = (0..SCENES.len()).filter(|scene| drawable(*scene)).collect();
        let mut steps = vec![
            Step::Present,
            Step::Split { discarded: false },
            Step::Split { discarded: true },
        ];
        if let Some(scene) = scenes.first() {
            steps.push(Step::Passes { scene: *scene });
        }
        for scene in scenes {
            steps.extend(SIZES.map(|size| Step::Scene { scene, size }));
        }
        Self {
            steps,
            index: 0,
            seconds: if seconds.is_finite() {
                seconds.clamp(1.0, LONGEST)
            } else {
                DEFAULT_SECONDS
            },
            elapsed: 0.0,
            measuring: false,
            frames: 0,
            measured: 0.0,
            late: 0,
            worst: 0.0,
            total: 0.0,
        }
    }

    /// The line the server gets as it starts.
    pub(super) fn start_line(&self, left_out: &[&str]) -> String {
        let about = self.steps.len() as f32 * (self.seconds + SETTLE);
        let mut line = format!(
            "visuals bench: starting, as the server asked: {} steps of {:.1} s, about {:.0} s; \
             the director, the sizing, and the film wait meanwhile",
            self.steps.len(),
            self.seconds,
            about
        );
        if !left_out.is_empty() {
            line.push_str(&format!(
                "; left out, as they can't draw now: {}",
                left_out.join(", ")
            ));
        }
        line
    }

    /// The last frame took `dt` seconds (`None` for the bench's first) on a
    /// screen refreshing every `period`: count it, and say what this frame
    /// draws.
    pub(super) fn frame(&mut self, dt: Option<f32>, period: f32) -> Tick {
        let mut tick = Tick::default();
        let Some(dt) = dt else {
            tick.step = self.steps.get(self.index).copied();
            return tick;
        };
        self.total += dt;
        self.elapsed += dt;
        if self.measuring {
            self.frames += 1;
            self.measured += dt;
            if dt > super::sizing::LATE_REFRESHES * period {
                self.late += 1;
            }
            self.worst = self.worst.max(dt);
        }
        if !self.measuring && self.elapsed >= SETTLE {
            self.measuring = true;
            tick.measuring_from_now = true;
        } else if self.measuring && self.elapsed >= SETTLE + self.seconds {
            tick.ended = Some(self.step_line());
            self.index += 1;
            self.elapsed = 0.0;
            self.measuring = false;
            self.frames = 0;
            self.measured = 0.0;
            self.late = 0;
            self.worst = 0.0;
        }
        tick.step = self.steps.get(self.index).copied();
        tick
    }

    fn step_line(&self) -> String {
        let frames = self.frames.max(1) as f32;
        format!(
            "visuals bench: {}: {:.1} fps, {:.0}% of frames late, worst {:.0} ms",
            self.steps[self.index].name(),
            self.frames as f32 / self.measured.max(1e-3),
            self.late as f32 * 100.0 / frames,
            self.worst * 1000.0,
        )
    }

    /// The line the server gets once it is done.
    pub(super) fn done_line(&self) -> String {
        format!("visuals bench: done in {:.0} s", self.total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_steps_through_the_fixed_costs_then_each_scene_at_each_size() {
        let mut bench = Bench::new(1.0, |scene| scene < 2);
        assert_eq!(bench.steps.len(), 4 + 2 * SIZES.len());
        assert!(bench.start_line(&["Diorama"]).contains("10 steps of 1.0 s"));
        let period = 1.0 / 60.0;
        let mut drawn = Vec::new();
        let mut lines = Vec::new();
        let mut tick = bench.frame(None, period);
        let mut starts = 0;
        while let Some(step) = tick.step {
            if drawn.last() != Some(&step) {
                drawn.push(step);
            }
            tick = bench.frame(Some(period), period);
            starts += usize::from(tick.measuring_from_now);
            lines.extend(tick.ended.take());
        }
        assert_eq!(drawn, bench.steps);
        assert_eq!(starts, bench.steps.len());
        assert_eq!(lines.len(), bench.steps.len());
        assert_eq!(
            lines[0],
            "visuals bench: the screen pass and the UI alone: 60.0 fps, 0% of frames late, \
             worst 17 ms"
        );
        assert!(lines[4].starts_with(&format!("visuals bench: {} at 100%", SCENES[0].name)));
        assert_eq!(bench.done_line(), "visuals bench: done in 18 s");
    }

    #[test]
    fn late_frames_are_counted_only_while_measuring() {
        let mut bench = Bench::new(2.0, |_| false);
        assert_eq!(bench.steps.len(), 3);
        let period = 1.0 / 60.0;
        bench.frame(None, period);
        // Settling: a slow frame isn't counted.
        bench.frame(Some(0.1), period);
        let mut line = None;
        for frame in 0..200 {
            let dt = if frame % 4 == 0 { 2.0 * period } else { period };
            if let Some(ended) = bench.frame(Some(dt), period).ended {
                line = Some(ended);
                break;
            }
        }
        let line = line.expect("the first step ends");
        assert!(line.contains("25% of frames late"), "{line}");
        assert!(line.contains("worst 33 ms"), "{line}");
    }
}
