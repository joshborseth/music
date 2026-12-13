//! The screen's own timing: how often it refreshes, and, where Android
//! tells (`EGL_ANDROID_get_frame_timestamps`), when each frame really
//! reached the screen and when the GPU finished it.
//!
//! The pace report (`Pace` in `mod.rs`) times frames on the CPU, which can't
//! tell a GPU that needs 20 ms a frame from a CPU that does, nor whether the
//! screen showed every frame for one refresh. Android's compositor knows:
//! each frame's display time and its GPU's finish come back a few frames
//! later, and are counted here into a line of their own for the server's
//! log. None of this asks the GPU driver for timer queries, which blank the
//! TV's Mali (#80): the times come from the platform's own fences.
//!
//! Where the GPU's time goes comes from fences too
//! (`EGL_ANDROID_native_fence_sync`): each frame marks the point after the
//! film's texture update, before anything of ours is drawn (`Timing::mark`),
//! and the kernel says when the GPU passed it. From the mark to the GPU's
//! finish is the frame's own drawing, the visuals and the UI; from the
//! previous frame's finish (or the mark, if later) to the mark passing is
//! time the GPU spent held up by something not ours: the video decoder's
//! frame not ready yet, or another app (the compositor) on the GPU.
//!
//! The refresh rate itself comes from the compositor's interval when it
//! says, else from Android's display, else 60 Hz is assumed. The film's
//! pacing (`film.rs`), the sizing's idea of a late frame (`sizing.rs`), and
//! the pace report's spans all follow it.

// Only Android tells frame times; elsewhere the counting is tested alone.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::collections::VecDeque;

/// Refresh rates outside this are not believed.
const SANE_HZ: std::ops::RangeInclusive<f64> = 20.0..=250.0;
/// Frames are asked about once they are this many frames old: by then a
/// frame on a 60 Hz screen has usually been shown.
const ASK_AFTER: usize = 3;
/// Android keeps the times of the last 8 frames; older ones are given up.
const GIVE_UP_AFTER: usize = 7;
/// The compositor's interval is read again every this many frames.
const INTERVAL_EVERY: u32 = 120;
/// Milliseconds kept apart in the histograms; longer goes in the last.
const HISTOGRAM_MS: usize = 100;
/// How long a frame takes from its start to the screen is the median of
/// this many of the latest frames shown...
const LATENCY_FRAMES: usize = 120;
/// ...once at least this many came back...
const LATENCY_LEAST: usize = 30;
/// ...and believed between these, in seconds.
const SANE_LATENCY: std::ops::RangeInclusive<f64> = 0.004..=0.15;

/// How often the screen refreshes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Refresh {
    /// Seconds between refreshes.
    pub period: f64,
}

impl Default for Refresh {
    fn default() -> Self {
        Self { period: 1.0 / 60.0 }
    }
}

impl Refresh {
    /// A refresh rate in Hz, if it is believable.
    pub fn from_hz(hz: f64) -> Option<Self> {
        SANE_HZ.contains(&hz).then_some(Self { period: 1.0 / hz })
    }

    pub fn hz(self) -> f64 {
        1.0 / self.period
    }

    /// `period` as `f32` seconds, for frame times.
    pub fn seconds(self) -> f32 {
        self.period as f32
    }
}

/// Where the refresh rate came from, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Assumed,
    /// Android's `Display.getRefreshRate`.
    Display,
    /// The compositor's own interval between refreshes.
    Compositor,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Assumed => "assumed",
            Self::Display => "the display's",
            Self::Compositor => "the compositor's",
        }
    }
}

/// What Android says of one frame, in nanoseconds of the monotonic clock.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameTimes {
    /// When our part of the frame began (`State::draw`).
    pub began: i64,
    /// When Slint's UI had issued everything (`AfterRendering`).
    pub flushed: Option<i64>,
    /// When the GPU finished the frame.
    pub gpu_done: Option<i64>,
    /// When the frame reached the screen; `None` for one never shown (the
    /// compositor took a newer one in its place).
    pub shown: Option<i64>,
    /// The compositor drew it with the GPU (no hardware overlay).
    pub composed_on_gpu: bool,
    /// When the frame's mark was flushed on the CPU (`Timing::mark`)...
    pub marked: Option<i64>,
    /// ...and when the GPU passed it.
    pub mark_passed: Option<i64>,
    /// The film showed alone, no live scene drawn.
    pub film_alone: bool,
}

/// Tenths of a millisecond kept apart, for times of a few milliseconds;
/// longer than `SPREAD_MS` goes in the last.
const SPREAD_MS: usize = 50;

/// How a time a frame was spread, by tenths of a millisecond.
#[derive(Debug, Clone)]
struct Spread {
    tenths: Vec<u32>,
}

impl Default for Spread {
    fn default() -> Self {
        Self {
            tenths: vec![0; SPREAD_MS * 10 + 1],
        }
    }
}

impl Spread {
    fn add(&mut self, nanos: i64) {
        let tenths = (nanos.max(0) as f64 / 1e5).round() as usize;
        let last = self.tenths.len() - 1;
        self.tenths[tenths.min(last)] += 1;
    }

    /// The milliseconds at `share` (0 to 1) of the count.
    fn at(&self, share: f64) -> Option<f64> {
        let total: u32 = self.tenths.iter().sum();
        if total == 0 {
            return None;
        }
        let want = (f64::from(total) * share).ceil().max(1.0) as u32;
        let mut seen = 0;
        self.tenths
            .iter()
            .position(|count| {
                seen += count;
                seen >= want
            })
            .map(|tenths| tenths as f64 / 10.0)
    }

    /// "4.2 ms (6.0 at the 90th percentile)", if any frame counted.
    fn line(&self) -> Option<String> {
        Some(format!(
            "{:.1} ms ({:.1} at the 90th)",
            self.at(0.5)?,
            self.at(0.9)?
        ))
    }
}

/// The frames on the screen since the last report.
#[derive(Debug, Clone)]
pub struct ScreenStats {
    frames: u32,
    /// Frames by how many refreshes they stayed on the screen: one (on
    /// time), two (the screen showed it again: a frame missed), more.
    held: [u32; 3],
    /// Frames the compositor never showed.
    unshown: u32,
    composed_on_gpu: u32,
    /// Frames of the film alone, and of those, composed on the GPU.
    film_frames: u32,
    film_composed_on_gpu: u32,
    /// The GPU's time drawing each frame, from its mark to its finish: of
    /// the film alone, and of live scenes.
    drawing_film: Spread,
    drawing_live: Spread,
    /// The GPU's time held up before each frame's mark passed.
    held_up: Spread,
    /// Milliseconds from the UI's flush to the GPU's finish.
    gpu_after_flush: [u32; HISTOGRAM_MS + 1],
    /// Milliseconds from a frame's start to the screen.
    latency: [u32; HISTOGRAM_MS + 1],
    last_shown: Option<i64>,
    /// When the GPU finished the frame counted last.
    last_gpu_done: Option<i64>,
}

impl Default for ScreenStats {
    fn default() -> Self {
        Self {
            frames: 0,
            held: [0; 3],
            unshown: 0,
            composed_on_gpu: 0,
            film_frames: 0,
            film_composed_on_gpu: 0,
            drawing_film: Spread::default(),
            drawing_live: Spread::default(),
            held_up: Spread::default(),
            gpu_after_flush: [0; HISTOGRAM_MS + 1],
            latency: [0; HISTOGRAM_MS + 1],
            last_shown: None,
            last_gpu_done: None,
        }
    }
}

fn add_ms(histogram: &mut [u32; HISTOGRAM_MS + 1], nanos: i64) {
    let ms = (nanos.max(0) as f64 / 1e6).round() as usize;
    histogram[ms.min(HISTOGRAM_MS)] += 1;
}

/// The millisecond at `share` (0 to 1) of `histogram`'s count.
fn percentile(histogram: &[u32; HISTOGRAM_MS + 1], share: f64) -> Option<usize> {
    let total: u32 = histogram.iter().sum();
    if total == 0 {
        return None;
    }
    let want = (f64::from(total) * share).ceil().max(1.0) as u32;
    let mut seen = 0;
    histogram.iter().position(|count| {
        seen += count;
        seen >= want
    })
}

impl ScreenStats {
    /// Count a frame whose times are all in, in the order they were drawn.
    pub fn record(&mut self, frame: FrameTimes, refresh: Refresh) {
        self.frames += 1;
        if frame.composed_on_gpu {
            self.composed_on_gpu += 1;
        }
        if frame.film_alone {
            self.film_frames += 1;
            if frame.composed_on_gpu {
                self.film_composed_on_gpu += 1;
            }
        }
        if let (Some(flushed), Some(done)) = (frame.flushed, frame.gpu_done) {
            add_ms(&mut self.gpu_after_flush, done - flushed);
        }
        if let (Some(marked), Some(passed)) = (frame.marked, frame.mark_passed) {
            // Held up: from when the GPU could have passed the mark (our
            // last frame finished and the mark was sent) to when it did.
            let free = self.last_gpu_done.map_or(marked, |done| done.max(marked));
            self.held_up.add(passed - free);
            if let (Some(flushed), Some(done)) = (frame.flushed, frame.gpu_done) {
                // Drawing starts once the mark passed and the rest is sent
                // (the UI's flush, near enough).
                let drawing = if frame.film_alone {
                    &mut self.drawing_film
                } else {
                    &mut self.drawing_live
                };
                drawing.add(done - passed.max(flushed));
            }
        }
        if frame.gpu_done.is_some() {
            self.last_gpu_done = frame.gpu_done;
        }
        let Some(shown) = frame.shown else {
            self.unshown += 1;
            return;
        };
        add_ms(&mut self.latency, shown - frame.began);
        if let Some(last) = self.last_shown
            && shown > last
        {
            // The last frame stayed up until this one came.
            let refreshes = ((shown - last) as f64 / 1e9 / refresh.period).round() as usize;
            self.held[refreshes.clamp(1, 3) - 1] += 1;
        }
        self.last_shown = Some(shown);
    }

    /// The line for the server's log, if any frame came back, and start
    /// over.
    pub fn take_line(&mut self, refresh: Refresh, source: Source) -> Option<String> {
        let (last_shown, last_gpu_done) = (self.last_shown, self.last_gpu_done);
        let stats = std::mem::take(self);
        self.last_shown = last_shown;
        self.last_gpu_done = last_gpu_done;
        let summary = stats.summary(refresh)?;
        Some(format!(
            "screen {:.2} Hz ({}): {summary}",
            refresh.hz(),
            source.label()
        ))
    }

    /// What the frames counted did on the screen, if any came back.
    pub fn summary(&self, refresh: Refresh) -> Option<String> {
        if self.frames == 0 {
            return None;
        }
        let shown: u32 = self.held.iter().sum();
        let share = |count: u32, of: u32| f64::from(count) * 100.0 / f64::from(of.max(1));
        let mut parts = Vec::new();
        if shown > 0 {
            // Each frame held n refreshes: the screen's new frames a second.
            let refreshes = self.held[0] + 2 * self.held[1] + 3 * self.held[2];
            let fps = f64::from(shown) * refresh.hz() / f64::from(refreshes.max(1));
            parts.push(format!(
                "about {fps:.1} new frames a second on it; frames held 1 refresh {:.1}%, \
                 2 {:.1}%, more {:.1}%",
                share(self.held[0], shown),
                share(self.held[1], shown),
                share(self.held[2], shown),
            ));
        }
        if self.unshown > 0 {
            parts.push(format!("{} drawn but never shown", self.unshown));
        }
        if let (Some(median), Some(high)) = (
            percentile(&self.gpu_after_flush, 0.5),
            percentile(&self.gpu_after_flush, 0.9),
        ) {
            parts.push(format!(
                "GPU done {median} ms after the UI's flush ({high} at the 90th percentile)"
            ));
        }
        if let (Some(median), Some(high)) = (
            percentile(&self.latency, 0.5),
            percentile(&self.latency, 0.9),
        ) {
            parts.push(format!(
                "{median} ms from a frame's start to the screen ({high} at the 90th)"
            ));
        }
        let mut drawing = Vec::new();
        if let Some(line) = self.drawing_film.line() {
            drawing.push(format!("the film alone {line}"));
        }
        if let Some(line) = self.drawing_live.line() {
            drawing.push(format!("live scenes {line}"));
        }
        if !drawing.is_empty() {
            parts.push(format!("GPU drawing a frame: {}", drawing.join(", ")));
        }
        if let Some(line) = self.held_up.line() {
            parts.push(format!(
                "GPU held up {line} before a frame (the decoder, or another app on the GPU)"
            ));
        }
        let mut composed = format!(
            "composed on the GPU {:.0}%",
            share(self.composed_on_gpu, self.frames)
        );
        if self.film_frames > 0 {
            composed.push_str(&format!(
                " (the film alone {:.0}% of {} frames)",
                share(self.film_composed_on_gpu, self.film_frames),
                self.film_frames
            ));
        }
        parts.push(composed);
        Some(parts.join("; "))
    }
}

/// A frame drawn, waiting for its times.
struct Pending {
    id: u64,
    times: FrameTimes,
    /// Frames drawn since.
    age: usize,
    /// The fence of its mark (`Timing::mark`), if it has one.
    #[cfg(target_os = "android")]
    fence: Option<egl::Fence>,
}

/// The screen's timing, as far as this device tells it.
pub struct Timing {
    refresh: Refresh,
    source: Source,
    #[cfg(target_os = "android")]
    egl: Option<egl::Timestamps>,
    /// Fences to mark each frame with, where the frame times are on too.
    #[cfg(target_os = "android")]
    fences: Option<egl::Fences>,
    pending: VecDeque<Pending>,
    stats: ScreenStats,
    /// A bench step's own count, while one is measured (`bench.rs`).
    bench: Option<ScreenStats>,
    /// Frames until the compositor's interval is read again.
    interval_in: u32,
    /// Seconds from the latest frames' start to the screen (`latency`).
    latencies: Latencies,
}

/// The latest frames' seconds from their start to the screen.
#[derive(Debug, Clone, Default)]
pub struct Latencies {
    recent: VecDeque<f64>,
}

impl Latencies {
    pub fn add(&mut self, seconds: f64) {
        if !seconds.is_finite() || seconds <= 0.0 {
            return;
        }
        self.recent.push_back(seconds);
        if self.recent.len() > LATENCY_FRAMES {
            self.recent.pop_front();
        }
    }

    /// Their median, once enough came back and it is believable.
    pub fn median(&self) -> Option<f64> {
        if self.recent.len() < LATENCY_LEAST {
            return None;
        }
        let mut sorted: Vec<f64> = self.recent.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        SANE_LATENCY.contains(&median).then_some(median)
    }
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            refresh: Refresh::default(),
            source: Source::Assumed,
            #[cfg(target_os = "android")]
            egl: None,
            #[cfg(target_os = "android")]
            fences: None,
            pending: VecDeque::new(),
            stats: ScreenStats::default(),
            bench: None,
            interval_in: 0,
            latencies: Latencies::default(),
        }
    }
}

/// Nanoseconds of the monotonic clock, as Android's frame times count.
pub fn monotonic_nanos() -> i64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid timespec to write into.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec as i64 * 1_000_000_000 + now.tv_nsec as i64
}

impl Timing {
    pub fn refresh(&self) -> Refresh {
        self.refresh
    }

    /// How long the latest frames took from their start to the screen, in
    /// seconds, when the compositor tells: what the visuals read the
    /// song's timeline ahead by (`Listener::set_show_ahead`).
    pub fn latency(&self) -> Option<f64> {
        self.latencies.median()
    }

    /// A new GL surface, its context current: find what this device tells.
    /// Returns a line for the server's log.
    pub fn set_up(&mut self) -> String {
        self.pending.clear();
        self.stats = ScreenStats::default();
        self.interval_in = 0;
        #[cfg(target_os = "android")]
        {
            if self.source == Source::Assumed
                && let Some(refresh) = egl::display_refresh()
            {
                self.refresh = refresh;
                self.source = Source::Display;
            }
            self.egl = egl::Timestamps::new();
            self.fences = self.egl.as_ref().and_then(|_| egl::Fences::new());
            self.read_interval();
        }
        let times = if self.has_times() {
            "the compositor's frame times on"
        } else {
            "no frame times from the compositor"
        };
        let fences = if self.has_fences() {
            ", the GPU's fences on"
        } else {
            ""
        };
        format!(
            "visuals: screen {:.2} Hz ({}), {times}{fences}",
            self.refresh.hz(),
            self.source.label()
        )
    }

    /// The surface is gone: forget it, without EGL calls.
    pub fn tear_down(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.egl = None;
            self.fences = None;
        }
        self.pending.clear();
    }

    fn has_fences(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.fences.is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            false
        }
    }

    fn has_times(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            self.egl.is_some()
        }
        #[cfg(not(target_os = "android"))]
        {
            false
        }
    }

    #[cfg(target_os = "android")]
    fn read_interval(&mut self) {
        if let Some(refresh) = self.egl.as_ref().and_then(egl::Timestamps::interval) {
            self.refresh = refresh;
            self.source = Source::Compositor;
        }
        self.interval_in = INTERVAL_EVERY;
    }

    /// A frame begins (our part, before Slint's UI): note it, and collect
    /// the times of the frames before it that are in.
    pub fn begin(&mut self) {
        #[cfg(target_os = "android")]
        {
            let Some(egl) = &self.egl else {
                return;
            };
            let began = monotonic_nanos();
            for frame in &mut self.pending {
                frame.age += 1;
            }
            let refresh = self.refresh;
            // The oldest first, so the screen's frames count in order.
            while let Some(frame) = self.pending.front() {
                if frame.age < ASK_AFTER {
                    break;
                }
                match egl.times(frame.id, frame.times) {
                    Some(mut times) => {
                        // The GPU finished the frame, so it passed the mark.
                        times.mark_passed = frame.fence.as_ref().and_then(egl::Fence::passed);
                        if let Some(shown) = times.shown {
                            self.latencies.add((shown - times.began) as f64 / 1e9);
                        }
                        self.stats.record(times, refresh);
                        if let Some(bench) = &mut self.bench {
                            bench.record(times, refresh);
                        }
                        self.pending.pop_front();
                    }
                    None if frame.age >= GIVE_UP_AFTER => {
                        self.pending.pop_front();
                    }
                    None => break,
                }
            }
            if let Some(id) = egl.next_frame_id() {
                self.pending.push_back(Pending {
                    id,
                    times: FrameTimes {
                        began,
                        ..FrameTimes::default()
                    },
                    age: 0,
                    fence: None,
                });
            }
            self.interval_in = self.interval_in.saturating_sub(1);
            if self.interval_in == 0 {
                self.read_interval();
            }
        }
    }

    /// Mark the frame begun last at this point of its GL commands, which
    /// `flush` sends to the GPU: the kernel says when the GPU passes it.
    /// Put it where a flush costs nothing (the film's texture update has
    /// just flushed, or nothing is drawn yet).
    pub fn mark(&mut self, flush: impl FnOnce()) {
        #[cfg(target_os = "android")]
        {
            let Some(fences) = &self.fences else {
                return;
            };
            let Some(frame) = self.pending.back_mut() else {
                return;
            };
            if frame.age != 0 || frame.fence.is_some() {
                return;
            }
            frame.fence = fences.mark(flush);
            if frame.fence.is_some() {
                frame.times.marked = Some(monotonic_nanos());
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = flush;
        }
    }

    /// Whether the frame begun last shows the film alone.
    pub fn film_alone(&mut self, alone: bool) {
        if let Some(frame) = self.pending.back_mut()
            && frame.age == 0
        {
            frame.times.film_alone = alone;
        }
    }

    /// Slint's UI has issued everything for the frame begun last.
    pub fn flushed(&mut self) {
        if let Some(frame) = self.pending.back_mut()
            && frame.age == 0
            && frame.times.flushed.is_none()
        {
            frame.times.flushed = Some(monotonic_nanos());
        }
    }

    /// The line for the server's log since the last, if the compositor
    /// told anything.
    pub fn take_line(&mut self) -> Option<String> {
        self.stats.take_line(self.refresh, self.source)
    }

    /// A bench step starts measuring: count its frames apart. (The times of
    /// the frames just before it come in over the next few frames; the
    /// step's settling covers them.)
    pub fn bench_start(&mut self) {
        self.bench = Some(ScreenStats::default());
    }

    /// What the bench step's frames did on the screen, if the compositor
    /// told.
    pub fn bench_take(&mut self) -> Option<String> {
        self.bench.take()?.summary(self.refresh)
    }
}

#[cfg(target_os = "android")]
mod egl {
    //! The few EGL calls this needs, declared here rather than through a
    //! crate: `libEGL` is in every Android.

    use std::ffi::{CStr, c_char, c_void};

    use jni::{jni_sig, jni_str};

    use super::{FrameTimes, Refresh};
    use crate::android_jni::{Attach, with_context_attached};

    type Display = *mut c_void;
    type Surface = *mut c_void;
    type Int = i32;
    type Boolean = u32;

    const EGL_TRUE: Boolean = 1;
    const EGL_EXTENSIONS: Int = 0x3055;
    const EGL_DRAW: Int = 0x3059;
    const EGL_TIMESTAMPS_ANDROID: Int = 0x3430;
    const EGL_COMPOSITE_INTERVAL_ANDROID: Int = 0x3432;
    const EGL_RENDERING_COMPLETE_TIME_ANDROID: Int = 0x3435;
    const EGL_COMPOSITION_LATCH_TIME_ANDROID: Int = 0x3436;
    const EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID: Int = 0x3439;
    const EGL_DISPLAY_PRESENT_TIME_ANDROID: Int = 0x343A;
    const PENDING: i64 = -2;
    const INVALID: i64 = -1;
    const EXTENSION: &str = "EGL_ANDROID_get_frame_timestamps";

    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetCurrentDisplay() -> Display;
        fn eglGetCurrentSurface(readdraw: Int) -> Surface;
        fn eglQueryString(display: Display, name: Int) -> *const c_char;
        fn eglSurfaceAttrib(
            display: Display,
            surface: Surface,
            attribute: Int,
            value: Int,
        ) -> Boolean;
        fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    }

    type NextFrameId = unsafe extern "C" fn(Display, Surface, *mut u64) -> Boolean;
    type CompositorTiming =
        unsafe extern "C" fn(Display, Surface, Int, *const Int, *mut i64) -> Boolean;
    type FrameTimestamps =
        unsafe extern "C" fn(Display, Surface, u64, Int, *const Int, *mut i64) -> Boolean;
    type Supported = unsafe extern "C" fn(Display, Surface, Int) -> Boolean;

    /// `Display.getRefreshRate()` of the Activity's display.
    pub fn display_refresh() -> Option<Refresh> {
        let hz = with_context_attached("refresh rate", Attach::Permanently, |env, context| {
            let manager = env
                .call_method(
                    context,
                    jni_str!("getWindowManager"),
                    jni_sig!("()Landroid/view/WindowManager;"),
                    &[],
                )?
                .l()?;
            let display = env
                .call_method(
                    &manager,
                    jni_str!("getDefaultDisplay"),
                    jni_sig!("()Landroid/view/Display;"),
                    &[],
                )?
                .l()?;
            Ok(env
                .call_method(&display, jni_str!("getRefreshRate"), jni_sig!("()F"), &[])?
                .f()?)
        });
        match hz {
            Ok(hz) => Refresh::from_hz(f64::from(hz)),
            Err(error) => {
                log::warn!("{error}");
                None
            }
        }
    }

    const EGL_SYNC_NATIVE_FENCE_ANDROID: u32 = 0x3144;
    const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: Int = 0x3145;
    const EGL_NO_NATIVE_FENCE_FD_ANDROID: Int = -1;
    const EGL_NONE: Int = 0x3038;
    const FENCE_EXTENSION: &str = "EGL_ANDROID_native_fence_sync";

    type Sync = *mut c_void;
    type CreateSync = unsafe extern "C" fn(Display, u32, *const Int) -> Sync;
    type DestroySync = unsafe extern "C" fn(Display, Sync) -> Boolean;
    type DupFence = unsafe extern "C" fn(Display, Sync) -> Int;

    fn has_extension(display: Display, name: &str) -> bool {
        // SAFETY: a plain query of a live display.
        let extensions = unsafe { eglQueryString(display, EGL_EXTENSIONS) };
        !extensions.is_null()
            && unsafe { CStr::from_ptr(extensions) }
                .to_string_lossy()
                .split(' ')
                .any(|known| known == name)
    }

    /// Native fences: points in the GL commands whose passing the kernel
    /// times.
    pub struct Fences {
        display: Display,
        create: CreateSync,
        destroy: DestroySync,
        dup: DupFence,
    }

    impl Fences {
        pub fn new() -> Option<Self> {
            // SAFETY: a plain query of the current context's display.
            let display = unsafe { eglGetCurrentDisplay() };
            if display.is_null() || !has_extension(display, FENCE_EXTENSION) {
                return None;
            }
            Some(Self {
                display,
                create: proc(c"eglCreateSyncKHR")?,
                destroy: proc(c"eglDestroySyncKHR")?,
                dup: proc(c"eglDupNativeFenceFDANDROID")?,
            })
        }

        /// A fence at this point of the commands, sent with `flush`.
        pub fn mark(&self, flush: impl FnOnce()) -> Option<Fence> {
            let attributes = [
                EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
                EGL_NO_NATIVE_FENCE_FD_ANDROID,
                EGL_NONE,
            ];
            // SAFETY: the current display, a list ended by EGL_NONE; the
            // fence's file exists once the commands are flushed.
            unsafe {
                let sync = (self.create)(
                    self.display,
                    EGL_SYNC_NATIVE_FENCE_ANDROID,
                    attributes.as_ptr(),
                );
                if sync.is_null() {
                    return None;
                }
                flush();
                let fd = (self.dup)(self.display, sync);
                (self.destroy)(self.display, sync);
                (fd >= 0).then_some(Fence(fd))
            }
        }
    }

    /// A native fence's file, closed when dropped.
    #[derive(Debug)]
    pub struct Fence(i32);

    /// `struct sync_fence_info` (`linux/sync_file.h`).
    #[repr(C)]
    struct FenceInfo {
        obj_name: [u8; 32],
        driver_name: [u8; 32],
        status: i32,
        flags: u32,
        timestamp_ns: u64,
    }

    /// `struct sync_file_info`.
    #[repr(C)]
    struct FileInfo {
        name: [u8; 32],
        status: i32,
        flags: u32,
        num_fences: u32,
        pad: u32,
        sync_fence_info: u64,
    }

    /// `SYNC_IOC_FILE_INFO`: `_IOWR('>', 4, struct sync_file_info)`.
    const SYNC_IOC_FILE_INFO: u32 =
        (3 << 30) | ((std::mem::size_of::<FileInfo>() as u32) << 16) | ((b'>' as u32) << 8) | 4;
    /// The most fences one file is read for.
    const MOST_FENCES: usize = 8;

    impl Fence {
        /// When the GPU passed it, in nanoseconds of the monotonic clock;
        /// `None` while it hasn't or if the kernel doesn't say.
        pub fn passed(&self) -> Option<i64> {
            // SAFETY: zeroed C structs the kernel fills; the array holds
            // as many fences as it is told.
            unsafe {
                let mut fences: [FenceInfo; MOST_FENCES] = std::mem::zeroed();
                let mut info: FileInfo = std::mem::zeroed();
                if libc::ioctl(self.0, SYNC_IOC_FILE_INFO as _, &raw mut info) != 0
                    || info.status != 1
                {
                    return None;
                }
                let count = info.num_fences as usize;
                if count == 0 || count > MOST_FENCES {
                    return None;
                }
                info = std::mem::zeroed();
                info.num_fences = count as u32;
                info.sync_fence_info = fences.as_mut_ptr() as u64;
                if libc::ioctl(self.0, SYNC_IOC_FILE_INFO as _, &raw mut info) != 0 {
                    return None;
                }
                fences[..count]
                    .iter()
                    .map(|fence| (fence.status == 1).then_some(fence.timestamp_ns as i64))
                    .collect::<Option<Vec<_>>>()?
                    .into_iter()
                    .max()
                    .filter(|nanos| *nanos > 0)
            }
        }
    }

    impl Drop for Fence {
        fn drop(&mut self) {
            // SAFETY: the file is ours alone.
            unsafe { libc::close(self.0) };
        }
    }

    /// The frame-times extension on the current surface.
    pub struct Timestamps {
        display: Display,
        surface: Surface,
        next_frame_id: NextFrameId,
        compositor_timing: Option<CompositorTiming>,
        frame_timestamps: FrameTimestamps,
        /// What to ask of each frame, and whether the screen's own time
        /// (display present) is among them, or only when the compositor
        /// took the frame (latch), which also comes once a refresh.
        names: Vec<Int>,
    }

    fn proc<T>(name: &CStr) -> Option<T> {
        // SAFETY: a nul-terminated name; the pointer is a function of
        // type `T` by the extension's definition.
        let address = unsafe { eglGetProcAddress(name.as_ptr()) };
        (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
    }

    impl Timestamps {
        /// Turn the frame times on for the current surface, if this
        /// device has them.
        pub fn new() -> Option<Self> {
            // SAFETY: plain queries of the current context's display.
            unsafe {
                let display = eglGetCurrentDisplay();
                let surface = eglGetCurrentSurface(EGL_DRAW);
                if display.is_null() || surface.is_null() {
                    return None;
                }
                let extensions = eglQueryString(display, EGL_EXTENSIONS);
                if extensions.is_null()
                    || !CStr::from_ptr(extensions)
                        .to_string_lossy()
                        .split(' ')
                        .any(|name| name == EXTENSION)
                {
                    return None;
                }
                let next_frame_id: NextFrameId = proc(c"eglGetNextFrameIdANDROID")?;
                let frame_timestamps: FrameTimestamps = proc(c"eglGetFrameTimestampsANDROID")?;
                let supported: Supported = proc(c"eglGetFrameTimestampSupportedANDROID")?;
                let compositor_timing: Option<CompositorTiming> =
                    proc(c"eglGetCompositorTimingANDROID");
                if eglSurfaceAttrib(display, surface, EGL_TIMESTAMPS_ANDROID, EGL_TRUE as Int)
                    != EGL_TRUE
                {
                    return None;
                }
                let has = |name| supported(display, surface, name) == EGL_TRUE;
                let shown = if has(EGL_DISPLAY_PRESENT_TIME_ANDROID) {
                    EGL_DISPLAY_PRESENT_TIME_ANDROID
                } else if has(EGL_COMPOSITION_LATCH_TIME_ANDROID) {
                    EGL_COMPOSITION_LATCH_TIME_ANDROID
                } else {
                    return None;
                };
                let mut names = vec![shown];
                for name in [
                    EGL_RENDERING_COMPLETE_TIME_ANDROID,
                    EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID,
                ] {
                    if has(name) {
                        names.push(name);
                    }
                }
                Some(Self {
                    display,
                    surface,
                    next_frame_id,
                    compositor_timing,
                    frame_timestamps,
                    names,
                })
            }
        }

        /// The id of the frame being drawn now.
        pub fn next_frame_id(&self) -> Option<u64> {
            let mut id = 0;
            // SAFETY: the surface frame times were turned on for.
            let done = unsafe { (self.next_frame_id)(self.display, self.surface, &mut id) };
            (done == EGL_TRUE).then_some(id)
        }

        /// The compositor's interval between refreshes.
        pub fn interval(&self) -> Option<Refresh> {
            let timing = self.compositor_timing?;
            let names = [EGL_COMPOSITE_INTERVAL_ANDROID];
            let mut values = [0i64];
            // SAFETY: one name, one value.
            let done = unsafe {
                timing(
                    self.display,
                    self.surface,
                    1,
                    names.as_ptr(),
                    values.as_mut_ptr(),
                )
            };
            if done != EGL_TRUE || values[0] <= 0 {
                return None;
            }
            Refresh::from_hz(1e9 / values[0] as f64)
        }

        /// `known` with the frame's times filled in, once they are all in.
        pub fn times(&self, id: u64, known: FrameTimes) -> Option<FrameTimes> {
            let mut values = vec![0i64; self.names.len()];
            // SAFETY: as many values as names.
            let done = unsafe {
                (self.frame_timestamps)(
                    self.display,
                    self.surface,
                    id,
                    self.names.len() as Int,
                    self.names.as_ptr(),
                    values.as_mut_ptr(),
                )
            };
            if done != EGL_TRUE || values.contains(&PENDING) {
                return None;
            }
            let at = |name: Int| {
                self.names
                    .iter()
                    .position(|known| *known == name)
                    .map(|index| values[index])
                    .filter(|value| *value != INVALID && *value > 0)
            };
            Some(FrameTimes {
                shown: at(self.names[0]),
                gpu_done: at(EGL_RENDERING_COMPLETE_TIME_ANDROID),
                composed_on_gpu: at(EGL_FIRST_COMPOSITION_GPU_FINISHED_TIME_ANDROID).is_some(),
                ..known
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    fn frame(began: i64, shown: Option<i64>) -> FrameTimes {
        FrameTimes {
            began,
            flushed: Some(began + 6 * MS),
            gpu_done: Some(began + 10 * MS),
            shown,
            composed_on_gpu: false,
            ..FrameTimes::default()
        }
    }

    #[test]
    fn a_locked_screen_holds_every_frame_one_refresh() {
        let refresh = Refresh::default();
        let mut stats = ScreenStats::default();
        let period = 16_666_667;
        for index in 0..600 {
            let began = index * period;
            stats.record(frame(began, Some(began + 3 * period)), refresh);
        }
        let line = stats.take_line(refresh, Source::Compositor).unwrap();
        assert_eq!(
            line,
            "screen 60.00 Hz (the compositor's): about 60.0 new frames a second on it; \
             frames held 1 refresh 100.0%, 2 0.0%, more 0.0%; \
             GPU done 4 ms after the UI's flush (4 at the 90th percentile); \
             50 ms from a frame's start to the screen (50 at the 90th); composed on the GPU 0%"
        );
        assert_eq!(stats.take_line(refresh, Source::Compositor), None);
    }

    #[test]
    fn frames_held_twice_and_never_shown_are_counted() {
        let refresh = Refresh::default();
        let mut stats = ScreenStats::default();
        let period = 16_666_667;
        let mut shown = 0;
        // Every tenth frame takes two refreshes; every fiftieth is replaced.
        for index in 1..=500i64 {
            shown += if index % 10 == 0 { 2 * period } else { period };
            let at = (index % 50 != 0).then_some(shown);
            stats.record(frame(shown - 3 * period, at), refresh);
        }
        let line = stats.take_line(refresh, Source::Display).unwrap();
        assert!(line.contains("(the display's)"), "{line}");
        assert!(line.contains("frames held 1 refresh"), "{line}");
        assert!(line.contains("; 10 drawn but never shown"), "{line}");
        assert!(stats.held == [0; 3]);
    }

    #[test]
    fn the_gpus_drawing_and_holdups_are_told_apart() {
        let refresh = Refresh::default();
        let mut stats = ScreenStats::default();
        let period = 16_666_667;
        for index in 0..120i64 {
            let began = index * period;
            let film_alone = index < 60;
            // Each frame marked 1 ms in and flushed at 6 ms. The film's
            // frames wait 4 ms on the decoder past the mark, then draw
            // 3 ms; the live ones pass the mark at once and draw 9 ms.
            let marked = began + MS;
            let (passed, drawing) = if film_alone {
                (marked + 4 * MS, 3 * MS)
            } else {
                (marked, 9 * MS)
            };
            let flushed = began + 6 * MS;
            stats.record(
                FrameTimes {
                    began,
                    flushed: Some(flushed),
                    gpu_done: Some(passed.max(flushed) + drawing),
                    shown: Some(began + 3 * period),
                    composed_on_gpu: film_alone && index % 2 == 0,
                    marked: Some(marked),
                    mark_passed: Some(passed),
                    film_alone,
                },
                refresh,
            );
        }
        let line = stats.take_line(refresh, Source::Compositor).unwrap();
        assert!(
            line.contains(
                "GPU drawing a frame: the film alone 3.0 ms (3.0 at the 90th), \
                 live scenes 9.0 ms (9.0 at the 90th)"
            ),
            "{line}"
        );
        // Half the frames held up 4 ms, the rest not at all.
        assert!(
            line.contains("GPU held up 0.0 ms (4.0 at the 90th) before a frame"),
            "{line}"
        );
        assert!(
            line.contains("composed on the GPU 25% (the film alone 50% of 60 frames)"),
            "{line}"
        );
    }

    #[test]
    fn only_believable_rates_are_taken() {
        assert_eq!(Refresh::from_hz(0.0), None);
        assert_eq!(Refresh::from_hz(1000.0), None);
        let fifty = Refresh::from_hz(50.0).unwrap();
        assert!((fifty.period - 0.02).abs() < 1e-12);
    }
}

#[cfg(test)]
mod latency_tests {
    use super::*;

    #[test]
    fn the_latency_is_the_median_of_the_latest_frames_once_enough_came_back() {
        let mut latencies = Latencies::default();
        for _ in 0..LATENCY_LEAST - 1 {
            latencies.add(0.04);
        }
        assert_eq!(latencies.median(), None);
        latencies.add(0.5);
        assert_eq!(latencies.median(), Some(0.04));
        // A screen whose frames all took longer than believable.
        for _ in 0..LATENCY_FRAMES {
            latencies.add(0.3);
        }
        assert_eq!(latencies.median(), None);
    }
}
