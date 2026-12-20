//! The film on Android: `AMediaCodec` (the NDK's hardware decoders, in
//! `libmediandk`) plays onto the film's own layer of the screen
//! (`java/FilmPlane.java`), which the TV's video hardware shows under the
//! app's window. The GPU has no part in it. One thread, `film-plane`, does
//! all of it: it wakes on each of the screen's refreshes (Android's
//! `AChoreographer`), feeds the decoder, and hands each decoded frame over
//! with the time it should show, a few refreshes ahead (`Slots`), so nothing
//! the UI thread does, and no short wait of its own, costs a frame. The
//! handful of NDK calls are declared here rather than through a crate.

use std::ffi::{CStr, c_char, c_int, c_long, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::{JClass, JObject, JValue};
use jni::refs::Global;
use jni::{EnvUnowned, NativeMethod, jni_sig, jni_str};

use super::{
    FETCH_TRIES, FilmClock, FilmFrames, FilmSource, Pacer, READ_AHEAD, READ_REST, Schedule, Slots, Stall, WAITING, frame_of,
    ideal_frame, micros_of, next_read, split_frames,
};
use crate::android_jni::{new_app_object, with_context};
use crate::catalog::StreamError;
use crate::view::PlayClock;

#[repr(C)]
struct AMediaCodec {
    _private: [u8; 0],
}
#[repr(C)]
struct AMediaFormat {
    _private: [u8; 0],
}
#[repr(C)]
struct ANativeWindow {
    _private: [u8; 0],
}
#[repr(C)]
#[derive(Default)]
struct BufferInfo {
    offset: i32,
    size: i32,
    presentation_time_us: i64,
    flags: u32,
}

#[link(name = "mediandk")]
unsafe extern "C" {
    fn AMediaCodec_createDecoderByType(mime: *const c_char) -> *mut AMediaCodec;
    fn AMediaCodec_configure(
        codec: *mut AMediaCodec,
        format: *const AMediaFormat,
        surface: *mut ANativeWindow,
        crypto: *mut c_void,
        flags: u32,
    ) -> i32;
    fn AMediaCodec_start(codec: *mut AMediaCodec) -> i32;
    fn AMediaCodec_stop(codec: *mut AMediaCodec) -> i32;
    fn AMediaCodec_delete(codec: *mut AMediaCodec) -> i32;
    fn AMediaCodec_flush(codec: *mut AMediaCodec) -> i32;
    fn AMediaCodec_dequeueInputBuffer(codec: *mut AMediaCodec, timeout_us: i64) -> isize;
    fn AMediaCodec_getInputBuffer(
        codec: *mut AMediaCodec,
        index: usize,
        size: *mut usize,
    ) -> *mut u8;
    fn AMediaCodec_queueInputBuffer(
        codec: *mut AMediaCodec,
        index: usize,
        offset: c_long,
        size: usize,
        time_us: u64,
        flags: u32,
    ) -> i32;
    fn AMediaCodec_dequeueOutputBuffer(
        codec: *mut AMediaCodec,
        info: *mut BufferInfo,
        timeout_us: i64,
    ) -> isize;
    fn AMediaCodec_releaseOutputBuffer(codec: *mut AMediaCodec, index: usize, render: bool) -> i32;
    fn AMediaCodec_releaseOutputBufferAtTime(
        codec: *mut AMediaCodec,
        index: usize,
        timestamp_ns: i64,
    ) -> i32;
    fn AMediaFormat_new() -> *mut AMediaFormat;
    fn AMediaFormat_delete(format: *mut AMediaFormat) -> i32;
    fn AMediaFormat_setInt32(format: *mut AMediaFormat, name: *const c_char, value: i32);
    fn AMediaFormat_setString(format: *mut AMediaFormat, name: *const c_char, value: *const c_char);
}

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut ANativeWindow;
    fn ANativeWindow_release(window: *mut ANativeWindow);
    fn ALooper_prepare(options: c_int) -> *mut c_void;
    fn ALooper_pollOnce(
        timeout_ms: c_int,
        fd: *mut c_int,
        events: *mut c_int,
        data: *mut *mut c_void,
    ) -> c_int;
    fn AChoreographer_getInstance() -> *mut c_void;
    fn AChoreographer_postFrameCallback(
        choreographer: *mut c_void,
        callback: unsafe extern "C" fn(frame_time_nanos: c_long, data: *mut c_void),
        data: *mut c_void,
    );
}

const MIME: &CStr = c"video/avc";
/// How long the thread waits for a refresh before it looks around anyway.
const REFRESH_WAIT_MS: c_int = 50;
/// How long it sleeps while there is nothing to play or nowhere to play it.
const IDLE_SLEEP: Duration = Duration::from_millis(10);
/// How long the fetcher waits for the render to reach the next frame.
const RENDER_WAIT: Duration = Duration::from_millis(250);
/// How long Android's main thread waits for the decoder to let go of a
/// surface that goes away.
const LET_GO_WAIT: Duration = Duration::from_millis(1500);
/// The largest frame the decoder takes, as `max-input-size`: two bytes a
/// pixel, about 4 MB at 1080p. An IDR at the server's 14 Mbit/s cap is a
/// few hundred kB; decoders size their input buffers for the picture,
/// which at 720p (the films before) was already enough, but may not be
/// for a 1080p keyframe of a busy picture, so ask.
fn max_input_size(width: u32, height: u32) -> i32 {
    (width.saturating_mul(height).saturating_mul(2)).clamp(2 << 20, 16 << 20) as i32
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// THE PLANE

/// The film's layer, as Android's main thread gives and takes it.
struct Plane {
    state: Mutex<PlaneState>,
    let_go: Condvar,
}

struct PlaneState {
    window: Option<Window>,
    /// Counts the surfaces, so the decoder notices a new one.
    surface: u64,
    /// The decoder plays on the surface it has.
    in_use: bool,
}

static PLANE: Plane = Plane {
    state: Mutex::new(PlaneState {
        window: None,
        surface: 0,
        in_use: false,
    }),
    let_go: Condvar::new(),
};

/// The `FilmPlane` (java/FilmPlane.java), made as the app starts.
static HELPER: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);

/// A surface to play on: this holds one reference to it. ANativeWindow is
/// safe to use from any thread.
struct Window(*mut ANativeWindow);
// SAFETY: see above.
unsafe impl Send for Window {}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the reference `ANativeWindow_fromSurface` took.
        unsafe { ANativeWindow_release(self.0) };
    }
}

/// `FilmPlane.surface`, on Android's main thread.
extern "system" fn surface<'local>(
    env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) {
    let mut state = lock(&PLANE.state);
    if surface.is_null() {
        // The surface dies when this returns: the decoder must be off it.
        let window = state.window.take();
        state.surface += 1;
        let waited = PLANE
            .let_go
            .wait_timeout_while(state, LET_GO_WAIT, |state| state.in_use)
            .unwrap_or_else(PoisonError::into_inner);
        if waited.1.timed_out() {
            log::warn!("film: the decoder did not let go of its surface in time");
        }
        drop(window);
        return;
    }
    // SAFETY: a live JNIEnv and Surface; the window holds its own reference.
    let window = unsafe { ANativeWindow_fromSurface(env.as_raw().cast(), surface.as_raw().cast()) };
    state.window = (!window.is_null()).then_some(Window(window));
    state.surface += 1;
}

/// Make the film's layer possible: call once, as the app starts.
pub fn prepare() {
    let made = with_context("film", |env, _| {
        // SAFETY: `surface` has the JNI signature this names, for a static
        // method.
        let plane = unsafe {
            let surface = NativeMethod::from_raw_parts(
                jni_str!("surface"),
                jni_str!("(Landroid/view/Surface;)V"),
                surface as *mut c_void,
            );
            new_app_object(env, "app.music.tv.FilmPlane", &[surface])
        }?;
        Ok(env.new_global_ref(plane)?)
    });
    match made {
        Ok(plane) => *lock(&HELPER) = Some(plane),
        Err(error) => log::error!("{error}; no films"),
    }
}

/// Put the layer up, with buffers of this size, or (`None`) take it down.
fn set_plane(size: Option<(u32, u32)>) -> Result<(), String> {
    let helper = lock(&HELPER);
    let Some(helper) = helper.as_ref() else {
        return Err("this TV gave the film no layer".into());
    };
    with_context("film", |env, _| {
        match size {
            Some((width, height)) => env.call_method(
                helper.as_ref(),
                jni_str!("show"),
                jni_sig!("(II)V"),
                &[JValue::Int(width as i32), JValue::Int(height as i32)],
            )?,
            None => {
                env.call_method(helper.as_ref(), jni_str!("hide"), jni_sig!("()V"), &[])?
            }
        };
        Ok(())
    })
}

// THE PLAYER

/// A film to play: its source, and what is known of it as it starts.
#[derive(Clone)]
struct Film {
    video_id: String,
    /// The queue's entry it plays for: the song's clock names it.
    entry_id: String,
    generation: u64,
    fps: u32,
    width: u32,
    height: u32,
    key_every: usize,
    source: Arc<FilmSource>,
}

/// What the UI thread and the film's thread share.
struct Shared {
    /// What to play (nothing: the layer comes down), counting the times it
    /// changed.
    order: Mutex<(u64, Option<Film>)>,
    ordered: Condvar,
    playing: AtomicBool,
    /// The order whose frames are on the screen in step with its song.
    in_step: AtomicU64,
    /// The last refresh that had the frame due.
    stepped: Mutex<Option<Instant>>,
    /// Seconds a refresh, as the bits of an f64.
    period: AtomicU64,
    frames: Mutex<FilmFrames>,
    stop: AtomicBool,
    /// The order that failed, and why, once one has.
    failed: Mutex<Option<(u64, String)>>,
}

impl Shared {
    fn fail(&self, order: u64, error: String) {
        let mut failed = lock(&self.failed);
        if failed.as_ref().is_none_or(|(failed, _)| *failed != order) {
            *failed = Some((order, error));
        }
    }
}

/// Plays films on the film's layer, one after another. Its thread lives as
/// long as the app and puts the layer up and takes it down itself, so the
/// UI never waits for the decoder.
pub struct Player {
    shared: Arc<Shared>,
    /// The order given last, and what it asked to play: the film, the
    /// queue's entry it plays for, and its index's generation.
    order: u64,
    plays: Option<(String, String, u64)>,
}

impl Player {
    /// A player in time with `clock`, playing nothing yet.
    pub fn new(clock: &PlayClock) -> Result<Self, String> {
        let shared = Arc::new(Shared {
            order: Mutex::new((0, None)),
            ordered: Condvar::new(),
            playing: AtomicBool::new(false),
            in_step: AtomicU64::new(0),
            stepped: Mutex::new(None),
            period: AtomicU64::new((1.0f64 / 60.0).to_bits()),
            frames: Mutex::new(FilmFrames::default()),
            stop: AtomicBool::new(false),
            failed: Mutex::new(None),
        });
        let (threads, clock) = (shared.clone(), clock.clone());
        std::thread::Builder::new()
            .name("film-plane".into())
            .spawn(move || run(&threads, &clock))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            shared,
            order: 0,
            plays: None,
        })
    }

    fn order(&mut self, film: Option<Film>) {
        self.order += 1;
        self.plays = film
            .as_ref()
            .map(|film| (film.video_id.clone(), film.entry_id.clone(), film.generation));
        *lock(&self.shared.order) = (self.order, film);
        self.shared.ordered.notify_all();
    }

    /// Play the film at `source` from now on, for the queue's entry
    /// `entry_id`. The last film's frame stays up until this one's first.
    pub fn play(&mut self, source: &Arc<FilmSource>, entry_id: &str) -> Result<(), String> {
        let film = {
            let index = source.index();
            Film {
                video_id: index.video_id.clone(),
                entry_id: entry_id.to_owned(),
                generation: index.generation,
                fps: index.fps,
                width: index.width,
                height: index.height,
                key_every: index.keyframe_every as usize,
                source: source.clone(),
            }
        };
        if film.fps == 0 || film.width == 0 || film.height == 0 {
            return Err("the film has no size yet".into());
        }
        self.order(Some(film));
        Ok(())
    }

    /// Stop, free the decoder, and take the layer down.
    pub fn rest(&mut self) {
        if self.plays.is_some() {
            self.order(None);
        }
    }

    /// Whether it plays this film, for this entry of the queue.
    pub fn plays(&self, video_id: &str, entry_id: &str, generation: u64) -> bool {
        self.plays.as_ref().is_some_and(|(video, entry, playing)| {
            video == video_id && entry == entry_id && *playing == generation
        })
    }

    /// The song plays (or is paused), on a screen refreshing every `period`
    /// seconds.
    pub fn set_playing(&self, playing: bool, period: f64) {
        self.shared.playing.store(playing, Ordering::Relaxed);
        self.shared
            .period
            .store(period.to_bits(), Ordering::Relaxed);
    }

    /// The film last asked for is on the screen, in step with its song.
    pub fn in_step(&self) -> bool {
        self.plays.is_some() && self.shared.in_step.load(Ordering::Relaxed) == self.order
    }

    /// How long the screen has gone without the frame it was due.
    pub fn out_of_step(&self) -> Duration {
        lock(&self.shared.stepped).map_or(Duration::ZERO, |last| last.elapsed())
    }

    /// Why the film last asked for stopped, if it did.
    pub fn failure(&self) -> Option<String> {
        lock(&self.shared.failed)
            .as_ref()
            .filter(|(order, _)| *order == self.order)
            .map(|(_, error)| error.clone())
    }

    /// What the screen was given since the last call.
    pub fn take_frames(&self) -> FilmFrames {
        std::mem::take(&mut *lock(&self.shared.frames))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.order(None);
    }
}

// THE SCREEN'S REFRESHES

/// This thread's looper and the Choreographer on it.
struct Vsync {
    choreographer: *mut c_void,
    /// When the latest refresh began, in nanoseconds of `now_nanos`; 0
    /// before the first. Boxed: the callback writes through a pointer.
    latest: Box<i64>,
    posted: bool,
}

/// The time Android stamps frames with: CLOCK_MONOTONIC, in nanoseconds.
fn now_nanos() -> i64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: writes the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
    i64::from(time.tv_sec) * 1_000_000_000 + i64::from(time.tv_nsec)
}

unsafe extern "C" fn on_frame(frame_time_nanos: c_long, data: *mut c_void) {
    // NOTE: `long` has 32 bits on 32-bit ARM, so only the time's low half
    // arrives there. It was moments ago: take the rest from the clock.
    let now = now_nanos();
    let ago = (now as u32).wrapping_sub(frame_time_nanos as u32);
    // SAFETY: `data` is `Vsync::latest`, alive as long as its thread polls.
    unsafe { *data.cast::<i64>() = now - i64::from(ago) };
}

impl Vsync {
    fn new() -> Result<Self, String> {
        // SAFETY: the Choreographer needs a looper on this thread, made here.
        let choreographer = unsafe {
            ALooper_prepare(0);
            AChoreographer_getInstance()
        };
        if choreographer.is_null() {
            return Err("Android tells nothing of the screen's refreshes".into());
        }
        Ok(Self {
            choreographer,
            latest: Box::new(0),
            posted: false,
        })
    }

    /// Wait for the next refresh, and return when it began. `None` when
    /// none came in a while (the screen is off).
    fn wait(&mut self) -> Option<i64> {
        let before = *self.latest;
        let data: *mut i64 = &mut *self.latest;
        if !self.posted {
            // SAFETY: the callback runs inside `ALooper_pollOnce` below, on
            // this thread, while `latest` lives.
            unsafe {
                AChoreographer_postFrameCallback(self.choreographer, on_frame, data.cast());
            }
            self.posted = true;
        }
        // SAFETY: polls this thread's own looper.
        unsafe {
            ALooper_pollOnce(
                REFRESH_WAIT_MS,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
        // SAFETY: `data` points into `self.latest`, which the callback wrote.
        let latest = unsafe { data.read_volatile() };
        if latest == before {
            return None;
        }
        self.posted = false;
        Some(latest)
    }
}

// THE FILM'S THREAD

/// One frame's bytes from the fetcher, for the decoder run `run`.
struct Packet {
    run: u64,
    frame: usize,
    bytes: Vec<u8>,
}

/// A film under way: what of it was fed, fetched, and shown.
struct Run {
    order: u64,
    film: Film,
    schedule: Schedule,
    clock: FilmClock,
    pacer: Pacer,
    slots: Slots,
    waiting: Option<Packet>,
    /// What the decoder's timestamps count from, in microseconds.
    stamped_from: i64,
    /// Decoded, its time not come: its buffer and which frame it is.
    held: Option<(usize, usize)>,
    /// The refresh being filled: when its frame shows, and which it is.
    due: Option<(i64, usize)>,
    /// The frame on the screen (or on its way there).
    showing: Option<usize>,
    /// Refreshes in a row whose frame was the one due.
    steady: u32,
    /// Refreshes in a row whose frame didn't come in time.
    missing: u32,
    /// The frames read so far, up to this one.
    read: Arc<AtomicUsize>,
    /// Enough of it was read to start.
    opened: bool,
    /// It has been in step: what it misses from here on can be seen. Before
    /// that the decoder is warming up behind the cover.
    seen: bool,
}

impl Run {
    fn new(order: u64, film: Film) -> Self {
        let frames = film.source.index().frames;
        Self {
            order,
            schedule: Schedule::new(frames, film.key_every),
            film,
            clock: FilmClock::default(),
            pacer: Pacer::default(),
            slots: Slots::default(),
            waiting: None,
            stamped_from: 0,
            held: None,
            due: None,
            showing: None,
            steady: 0,
            missing: 0,
            read: Arc::default(),
            opened: false,
            seen: false,
        }
    }

    /// Add to the frames' count, once the film can be seen.
    fn count(&self, shared: &Shared, add: impl FnOnce(&mut FilmFrames)) {
        if self.seen {
            add(&mut lock(&shared.frames));
        }
    }

    /// A refresh has the frame due, `target`.
    fn steady(&mut self, shared: &Shared, target: usize) {
        self.steady = self.steady.saturating_add(1);
        self.missing = 0;
        let enough = self.schedule.clamp(target + READ_AHEAD);
        self.opened |= self.read.load(Ordering::Relaxed) > enough;
        if self.steady >= STEADY && self.opened {
            self.seen = true;
            *lock(&shared.stepped) = Some(Instant::now());
            shared.in_step.store(self.order, Ordering::Relaxed);
        }
    }
}

/// The decoder's timestamps go up from one fresh start to the next, this far
/// each, longer than any film: handed a time before one it still waits to
/// see shown, MediaCodec logs a complaint with every frame.
const RUN_MICROS: i64 = 100_000_000_000;

/// The frames in a row that make a film in step (`Player::in_step`).
const STEADY: u32 = 3;

/// The film's thread, until the player is dropped.
fn run(shared: &Arc<Shared>, clock: &PlayClock) {
    let vsync = Vsync::new();
    let (sender, packets) = sync_channel::<Packet>(WAITING);
    // Counts the decoder's fresh starts: a fetcher of an earlier one ends.
    let starts = Arc::new(AtomicU64::new(0));
    let mut vsync = match vsync {
        Ok(vsync) => vsync,
        Err(error) => {
            // Every film asked for fails the same way.
            while let Some((order, _)) = next_order(shared) {
                shared.fail(order, error.clone());
            }
            return;
        }
    };
    while let Some((order, film)) = next_order(shared) {
        if let Err(error) = set_plane(Some((film.width, film.height))) {
            shared.fail(order, error);
            continue;
        }
        play(
            shared, clock, &mut vsync, &starts, &sender, &packets, order, film,
        );
        // The decoder is gone: the layer can go too.
        starts.fetch_add(1, Ordering::Relaxed);
        if let Err(error) = set_plane(None) {
            log::warn!("{error}");
        }
    }
}

/// Wait for a film to play that hasn't failed. `None` when the player is
/// gone.
fn next_order(shared: &Shared) -> Option<(u64, Film)> {
    let mut order = lock(&shared.order);
    loop {
        if shared.stop.load(Ordering::Relaxed) {
            return None;
        }
        let failed = lock(&shared.failed).as_ref().map(|(order, _)| *order);
        if let (number, Some(film)) = &*order
            && Some(*number) != failed
        {
            return Some((*number, film.clone()));
        }
        order = shared
            .ordered
            .wait(order)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// Play films on the layer, `film` first, until none is asked for.
#[allow(clippy::too_many_arguments)]
fn play(
    shared: &Arc<Shared>,
    clock: &PlayClock,
    vsync: &mut Vsync,
    starts: &Arc<AtomicU64>,
    sender: &SyncSender<Packet>,
    packets: &Receiver<Packet>,
    order: u64,
    film: Film,
) {
    /// Says the decoder is off the surface, however playing ends.
    struct OffTheSurface;
    impl Drop for OffTheSurface {
        fn drop(&mut self) {
            lock(&PLANE.state).in_use = false;
            PLANE.let_go.notify_all();
        }
    }
    // Declared first, so dropped last: after the decoder.
    let _off = OffTheSurface;
    let mut codec: Option<Codec> = None;
    let mut surface = 0;
    let mut run = Run::new(order, film);
    loop {
        // Another film, or none.
        {
            let (order, film) = &*lock(&shared.order);
            match film {
                None => return,
                Some(film) if *order != run.order => run = Run::new(*order, film.clone()),
                Some(_) => {}
            }
        }
        // The surface went, or another came: the decoder belongs to the old.
        let window = {
            let mut plane = lock(&PLANE.state);
            if plane.surface != surface {
                surface = plane.surface;
                codec = None;
                run = Run::new(run.order, run.film);
                plane.in_use = plane.window.is_some();
                PLANE.let_go.notify_all();
            }
            plane.window.as_ref().map(|window| window.0)
        };
        let Some(window) = window else {
            std::thread::sleep(IDLE_SLEEP);
            continue;
        };
        if codec.as_ref().is_none_or(|codec| !codec.fits(&run.film)) {
            // One decoder at a time: the old one goes first.
            drop(codec.take());
            match Codec::new(&run.film, window) {
                Ok(made) => codec = Some(made),
                Err(error) => return shared.fail(run.order, error),
            }
        }
        let playing_on = codec.as_ref().expect("made above");
        let Some(refresh) = vsync.wait() else {
            continue;
        };
        if let Err(error) = turn(
            shared, &mut run, playing_on, clock, refresh, starts, sender, packets,
        ) {
            log::warn!("film of {}: {error}", run.film.video_id);
            return shared.fail(run.order, error);
        }
    }
}

/// What the film's thread does each refresh, which began at `refresh`: pick
/// the frames of the refreshes to come, feed the decoder toward them, and
/// hand over each that is decoded.
#[allow(clippy::too_many_arguments)]
fn turn(
    shared: &Arc<Shared>,
    run: &mut Run,
    codec: &Codec,
    clock: &PlayClock,
    refresh: i64,
    starts: &Arc<AtomicU64>,
    sender: &SyncSender<Packet>,
    packets: &Receiver<Packet>,
) -> Result<(), String> {
    let period = f64::from_bits(shared.period.load(Ordering::Relaxed));
    let playing = shared.playing.load(Ordering::Relaxed);
    let fps = f64::from(run.film.fps);
    // The film's length, once its render has started.
    run.schedule.set_frames(run.film.source.index().frames);
    loop {
        // The next refresh to fill, and the frame it shows.
        let (at, target) = match run.due {
            Some((at, target)) if Slots::in_time(at, refresh, period) => (at, target),
            late => {
                if let Some((_, frame)) = late {
                    // Its frame wasn't there in time: the last one stays.
                    let fed = run.schedule.has_fed(frame);
                    run.missing += 1;
                    let stall = Stall {
                        refreshes: run.missing,
                        at: frame as f64 / fps,
                        decoding: run.schedule.in_decoder(),
                    };
                    run.count(shared, |frames| {
                        if fed {
                            frames.undecoded += 1;
                        } else {
                            frames.unread += 1;
                        }
                        frames.stalled(stall);
                    });
                    run.steady = 0;
                    run.due = None;
                }
                let Some((at, refreshes)) = run.slots.next(refresh, period) else {
                    break;
                };
                if refreshes > 1 {
                    run.count(shared, |frames| frames.overslept += refreshes - 1);
                }
                // Where the song will be when that refresh is on the screen.
                let ahead = (Slots::on_screen(at, period) - now_nanos()) as f64 / 1e9;
                let song = clock
                    .seconds()
                    .filter(|(entry_id, _)| *entry_id == run.film.entry_id)
                    .map(|(_, seconds)| if playing { seconds + ahead } else { seconds });
                let Some(seconds) = run.clock.tick(refreshes, period, song, playing) else {
                    break;
                };
                let expected = f64::from(refreshes) * period * fps;
                let target = run.pacer.next(ideal_frame(seconds, fps), expected);
                let target = run.schedule.clamp(target);
                run.due = Some((at, target));
                (at, target)
            }
        };

        if run.schedule.needs_seek(target) {
            // Buffers held from before the flush are gone with it.
            run.held = None;
            run.waiting = None;
            codec.flush()?;
            let from = run.schedule.seek(target);
            let this = starts.fetch_add(1, Ordering::Relaxed) + 1;
            run.stamped_from = this as i64 * RUN_MICROS;
            // Its own count: an earlier run's fetcher may still be reading.
            run.read = Arc::default();
            spawn_fetcher(run, from, this, starts, sender, shared);
            run.showing = None;
            run.steady = 0;
        }
        feed(run, codec, target, starts.load(Ordering::Relaxed), packets)?;

        // The frame already up is the one due (a pause): nothing to show.
        if run.showing == Some(target) {
            if playing {
                run.count(shared, |frames| frames.repeated += 1);
            }
            run.due = None;
            run.steady(shared, target);
            continue;
        }
        // Drop what comes before it, and show it if it is decoded.
        let decoded = loop {
            let Some((index, frame)) = run.held.take().map_or_else(
                || {
                    codec.dequeue(0).map(|decoded| {
                        decoded.map(|(index, micros)| {
                            (index, frame_of(micros - run.stamped_from, run.film.fps))
                        })
                    })
                },
                |held| Ok(Some(held)),
            )?
            else {
                break None;
            };
            if frame < target {
                codec.release(index, None)?;
                continue;
            }
            run.held = Some((index, frame));
            break Some((index, frame));
        };
        match decoded {
            Some((index, frame)) if frame == target => {
                codec.release(index, Some(at))?;
                run.held = None;
                let skipped = run
                    .showing
                    .map_or(0, |last| frame.saturating_sub(last + 1));
                run.count(shared, |frames| {
                    frames.shown += 1;
                    if (1..super::SEEK_FRAMES).contains(&skipped) {
                        frames.dropped += skipped as u32;
                    }
                });
                run.schedule.showed(frame);
                run.showing = Some(frame);
                run.due = None;
                run.steady(shared, target);
            }
            // Decoded past it (the target went back a little): hold still.
            Some(_) => run.due = None,
            // Not decoded yet: look again at the next refresh.
            None => break,
        }
    }
    if run.steady == 0 {
        shared
            .in_step
            .compare_exchange(run.order, 0, Ordering::Relaxed, Ordering::Relaxed)
            .ok();
    }
    Ok(())
}

/// Feed the decoder the frames due soon after `target`.
fn feed(
    run: &mut Run,
    codec: &Codec,
    target: usize,
    this: u64,
    packets: &Receiver<Packet>,
) -> Result<(), String> {
    while let Some(frame) = run.schedule.wants(target) {
        let packet = match run.waiting.take() {
            Some(packet) => packet,
            None => match next_packet(packets, this, frame) {
                Some(packet) => packet,
                None => return Ok(()),
            },
        };
        if !codec.queue(&packet.bytes, run.stamped_from + micros_of(frame, run.film.fps))? {
            run.waiting = Some(packet);
            return Ok(());
        }
        run.schedule.fed();
    }
    Ok(())
}

/// The next packet of run `run`, which is frame `frame`; earlier runs'
/// packets are dropped on the way.
fn next_packet(packets: &Receiver<Packet>, run: u64, frame: usize) -> Option<Packet> {
    loop {
        match packets.try_recv() {
            Ok(packet) if packet.run == run => {
                debug_assert_eq!(packet.frame, frame);
                return Some(packet);
            }
            Ok(_) => continue,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return None,
        }
    }
}

/// Read the film from `from` on, a batch at a time, only frames already
/// rendered, until the run changes. Waits for the render when it gets
/// there; stops at the film's end, when the stream is gone (marking the
/// index stale, so the UI asks for it again), or after failing
/// `FETCH_TRIES` times in a row (the player then fails).
fn spawn_fetcher(
    playing: &Run,
    from: usize,
    this_run: u64,
    run: &Arc<AtomicU64>,
    sender: &SyncSender<Packet>,
    shared: &Arc<Shared>,
) {
    let order = playing.order;
    let film = playing.film.clone();
    let read_to = playing.read.clone();
    let source = film.source.clone();
    let run = run.clone();
    let sender = sender.clone();
    let failed = shared.clone();
    let shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("film-fetch".into())
        .spawn(move || {
            let current =
                || run.load(Ordering::Relaxed) == this_run && !shared.stop.load(Ordering::Relaxed);
            let mut next = from;
            let mut failures = 0u32;
            while current() {
                // What to read, from the index as it is now.
                let read = {
                    let index = source.index();
                    if index.generation != film.generation || index.stale {
                        return;
                    }
                    if index.frames.is_some_and(|frames| next >= frames) {
                        return;
                    }
                    next_read(next, index.ready()).map(|end| {
                        (
                            end,
                            index.stream_path.clone(),
                            index.offsets[next..=end].to_vec(),
                        )
                    })
                };
                let Some((end, path, offsets)) = read else {
                    std::thread::sleep(RENDER_WAIT);
                    continue;
                };
                let (start, stop) = (offsets[0], offsets[offsets.len() - 1]);
                let asked = Instant::now();
                match (source.fetch)(&path, start, stop) {
                    Ok(bytes) => {
                        failures = 0;
                        read_to.store(end, Ordering::Relaxed);
                        let frames = split_frames(&offsets, 0, end - next, &bytes);
                        for (frame, bytes) in (next..end).zip(frames) {
                            if !current()
                                || sender
                                    .send(Packet {
                                        run: this_run,
                                        frame,
                                        bytes,
                                    })
                                    .is_err()
                            {
                                return;
                            }
                        }
                        next = end;
                        if next > from + READ_AHEAD && asked.elapsed() < READ_REST {
                            std::thread::sleep(READ_REST);
                        }
                    }
                    Err(StreamError::Gone) => {
                        log::info!(
                            "film of {}: the stream is gone; asking again",
                            film.video_id
                        );
                        source.index().stale = true;
                        return;
                    }
                    Err(StreamError::Failed(error)) => {
                        failures += 1;
                        log::warn!("film: reading frames {next}..{end}: {error}");
                        if failures >= FETCH_TRIES {
                            shared.fail(
                                order,
                                format!("reading its stream failed {failures} times: {error}"),
                            );
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(u64::from(failures)));
                    }
                }
            }
        });
    if let Err(error) = spawned {
        failed.fail(order, format!("no fetcher: {error}"));
    }
}

/// The hardware decoder, configured to draw into the window.
struct Codec {
    codec: *mut AMediaCodec,
    width: u32,
    height: u32,
}

impl Codec {
    /// A decoder onto `window`, which must live until this returns (the
    /// decoder takes its own reference).
    fn new(film: &Film, window: *mut ANativeWindow) -> Result<Self, String> {
        unsafe {
            let codec = AMediaCodec_createDecoderByType(MIME.as_ptr());
            if codec.is_null() {
                return Err("no H.264 decoder".into());
            }
            let made = Self {
                codec,
                width: film.width,
                height: film.height,
            };
            let format = AMediaFormat_new();
            AMediaFormat_setString(format, c"mime".as_ptr(), MIME.as_ptr());
            AMediaFormat_setInt32(format, c"width".as_ptr(), film.width as i32);
            AMediaFormat_setInt32(format, c"height".as_ptr(), film.height as i32);
            AMediaFormat_setInt32(
                format,
                c"max-input-size".as_ptr(),
                max_input_size(film.width, film.height),
            );
            // Ask for real-time decoding (MediaFormat.KEY_PRIORITY).
            AMediaFormat_setInt32(format, c"priority".as_ptr(), 0);
            let configured =
                AMediaCodec_configure(codec, format, window, std::ptr::null_mut(), 0);
            AMediaFormat_delete(format);
            if configured != 0 {
                return Err(format!("configuring the decoder failed ({configured})"));
            }
            let started = AMediaCodec_start(codec);
            if started != 0 {
                return Err(format!("starting the decoder failed ({started})"));
            }
            Ok(made)
        }
    }

    fn flush(&self) -> Result<(), String> {
        match unsafe { AMediaCodec_flush(self.codec) } {
            0 => Ok(()),
            code => Err(format!("flushing the decoder failed ({code})")),
        }
    }

    /// Queue one frame's bytes. False when the decoder has no room now.
    fn queue(&self, bytes: &[u8], micros: i64) -> Result<bool, String> {
        unsafe {
            let index = AMediaCodec_dequeueInputBuffer(self.codec, 0);
            if index < 0 {
                return Ok(false);
            }
            let index = index as usize;
            let mut size = 0usize;
            let buffer = AMediaCodec_getInputBuffer(self.codec, index, &mut size);
            if buffer.is_null() || size < bytes.len() {
                return Err(format!(
                    "an input buffer of {size} bytes for a frame of {}",
                    bytes.len()
                ));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
            match AMediaCodec_queueInputBuffer(self.codec, index, 0, bytes.len(), micros as u64, 0)
            {
                0 => Ok(true),
                code => Err(format!("queueing a frame failed ({code})")),
            }
        }
    }

    /// The next decoded frame: its buffer and timestamp.
    fn dequeue(&self, wait_us: i64) -> Result<Option<(usize, i64)>, String> {
        let mut info = BufferInfo::default();
        let index = unsafe { AMediaCodec_dequeueOutputBuffer(self.codec, &mut info, wait_us) };
        if index >= 0 {
            return Ok(Some((index as usize, info.presentation_time_us)));
        }
        match index {
            // Try again later; the output format or buffers changed.
            -1 | -2 | -3 => Ok(None),
            code => Err(format!("reading a decoded frame failed ({code})")),
        }
    }

    /// Give a decoded frame's buffer back: to show from the first refresh
    /// after `at` (in nanoseconds of `now_nanos`), or unseen.
    fn release(&self, index: usize, at: Option<i64>) -> Result<(), String> {
        let released = unsafe {
            match at {
                Some(at) => AMediaCodec_releaseOutputBufferAtTime(self.codec, index, at),
                None => AMediaCodec_releaseOutputBuffer(self.codec, index, false),
            }
        };
        match released {
            0 => Ok(()),
            code => Err(format!("releasing a frame failed ({code})")),
        }
    }

    /// Whether it decodes a film of this size.
    fn fits(&self, film: &Film) -> bool {
        (self.width, self.height) == (film.width, film.height)
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        unsafe {
            AMediaCodec_stop(self.codec);
            AMediaCodec_delete(self.codec);
        }
    }
}
