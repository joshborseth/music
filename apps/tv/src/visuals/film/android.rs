//! The film on Android: `AMediaCodec` (the NDK's hardware decoders, in
//! `libmediandk`) draws into a `SurfaceTexture` made over JNI, which the
//! visuals sample as an external texture (`film.glsl`). The handful of NDK
//! calls are declared here rather than through a crate.

use std::ffi::{CStr, c_char, c_long, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use glow::HasContext;
use jni::objects::{JFloatArray, JObject, JValue};
use jni::refs::Global;
use jni::{jni_sig, jni_str};

use super::{
    FETCH_TRIES, FilmSource, Release, Schedule, WAITING, frame_of, micros_of, next_read,
    split_frames,
};
use crate::android_jni::{Attach, Failure, with_context_attached};
use crate::catalog::StreamError;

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
    fn AMediaFormat_new() -> *mut AMediaFormat;
    fn AMediaFormat_delete(format: *mut AMediaFormat) -> i32;
    fn AMediaFormat_setInt32(format: *mut AMediaFormat, name: *const c_char, value: i32);
    fn AMediaFormat_setString(format: *mut AMediaFormat, name: *const c_char, value: *const c_char);
}

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut ANativeWindow;
    fn ANativeWindow_release(window: *mut ANativeWindow);
}

const MIME: &CStr = c"video/avc";
/// `GL_TEXTURE_EXTERNAL_OES` and its binding.
const TEXTURE_EXTERNAL: u32 = 0x8D65;
const TEXTURE_BINDING_EXTERNAL: u32 = 0x8D67;
/// How long the decoder thread waits for a decoded frame each turn: a
/// quarter of a frame at 60 fps.
const OUTPUT_WAIT_US: i64 = 4_000;
/// How long a held frame waits before the decoder looks again.
const HOLD_SLEEP: Duration = Duration::from_millis(2);
/// How long the fetcher waits for the render to reach the next frame.
const RENDER_WAIT: Duration = Duration::from_millis(250);
/// The largest frame the decoder takes, as `max-input-size`: two bytes a
/// pixel, about 4 MB at 1080p. An IDR at the server's 25 Mbit/s cap is a
/// few hundred kB; decoders size their input buffers for the picture,
/// which at 720p (the films before) was already enough, but may not be
/// for a 1080p keyframe of a busy picture, so ask.
fn max_input_size(width: u32, height: u32) -> i32 {
    (width.saturating_mul(height).saturating_mul(2)).clamp(2 << 20, 16 << 20) as i32
}

/// What the UI thread and the decoder thread share.
struct Shared {
    /// The frame the next refresh shows; `usize::MAX` until it is known.
    target: AtomicUsize,
    /// The last frame released to the surface, `usize::MAX` before one.
    released: AtomicUsize,
    /// Frames released so far.
    shown: AtomicU64,
    stop: AtomicBool,
    /// Why the decoder (or the fetcher) gave up, once it has.
    failed: Mutex<Option<String>>,
}

impl Shared {
    fn fail(&self, error: String) {
        if let Ok(mut failed) = self.failed.lock()
            && failed.is_none()
        {
            *failed = Some(error);
        }
    }
}

/// The window the decoder draws into. ANativeWindow is safe to use from
/// any thread.
struct Window(*mut ANativeWindow);
// SAFETY: see above; the decoder thread owns its reference.
unsafe impl Send for Window {}

/// What the player knows of its film when it starts.
#[derive(Clone)]
struct Film {
    video_id: String,
    generation: u64,
    fps: u32,
    width: u32,
    height: u32,
    key_every: usize,
}

/// A song's film playing into an external texture.
pub struct Player {
    film: Film,
    source: Arc<FilmSource>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    texture: glow::Texture,
    surface_texture: Global<JObject<'static>>,
    surface: Global<JObject<'static>>,
    matrix: Global<JFloatArray<'static>>,
    transform: [f32; 16],
    /// Frames released when the texture was last updated.
    latched: u64,
    /// The texture has a frame of this film.
    ready: bool,
}

impl Player {
    /// Make the texture and its `SurfaceTexture`, and start decoding.
    /// Call on the GL thread, with the context current.
    pub fn start(gl: &glow::Context, source: &Arc<FilmSource>) -> Result<Self, String> {
        let film = {
            let index = source.index();
            Film {
                video_id: index.video_id.clone(),
                generation: index.generation,
                fps: index.fps,
                width: index.width,
                height: index.height,
                key_every: index.keyframe_every as usize,
            }
        };
        if film.fps == 0 || film.width == 0 || film.height == 0 {
            return Err("the film has no size yet".into());
        }
        let texture = unsafe {
            let texture = gl.create_texture()?;
            let bound = gl.get_parameter_texture(TEXTURE_BINDING_EXTERNAL);
            gl.bind_texture(TEXTURE_EXTERNAL, Some(texture));
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(TEXTURE_EXTERNAL, name, value as i32);
            }
            gl.bind_texture(TEXTURE_EXTERNAL, bound);
            texture
        };
        let made = with_context_attached("film", Attach::Permanently, |env, _| {
            let surface_texture = env.new_object(
                jni_str!("android/graphics/SurfaceTexture"),
                jni_sig!("(I)V"),
                &[JValue::Int(texture.0.get() as i32)],
            )?;
            env.call_method(
                &surface_texture,
                jni_str!("setDefaultBufferSize"),
                jni_sig!("(II)V"),
                &[
                    JValue::Int(film.width as i32),
                    JValue::Int(film.height as i32),
                ],
            )?;
            let surface = env.new_object(
                jni_str!("android/view/Surface"),
                jni_sig!("(Landroid/graphics/SurfaceTexture;)V"),
                &[JValue::Object(&surface_texture)],
            )?;
            // SAFETY: a live JNIEnv and Surface; the window holds its own
            // reference to the Surface's buffer queue.
            let window =
                unsafe { ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast()) };
            if window.is_null() {
                return Err(Failure::Message("the Surface has no window".into()));
            }
            let matrix = env.new_float_array(16)?;
            Ok((
                env.new_global_ref(surface_texture)?,
                env.new_global_ref(surface)?,
                env.new_global_ref(matrix)?,
                Window(window),
            ))
        });
        let (surface_texture, surface, matrix, window) = match made {
            Ok(made) => made,
            Err(error) => {
                unsafe { gl.delete_texture(texture) };
                return Err(error);
            }
        };
        let shared = Arc::new(Shared {
            target: AtomicUsize::new(usize::MAX),
            released: AtomicUsize::new(usize::MAX),
            shown: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            failed: Mutex::new(None),
        });
        let thread = {
            let shared = shared.clone();
            let film = film.clone();
            let source = source.clone();
            std::thread::Builder::new()
                .name("film-decode".into())
                .spawn(move || {
                    if let Err(error) = decode(&film, &source, &shared, window) {
                        log::warn!("film of {}: {error}", film.video_id);
                        shared.fail(error);
                    }
                })
                .map_err(|error| error.to_string())?
        };
        Ok(Self {
            film,
            source: source.clone(),
            shared,
            thread: Some(thread),
            texture,
            surface_texture,
            surface,
            matrix,
            transform: [0.0; 16],
            latched: 0,
            ready: false,
        })
    }

    pub fn video_id(&self) -> &str {
        &self.film.video_id
    }

    /// The index generation it plays (`FilmIndex::generation`).
    pub fn generation(&self) -> u64 {
        self.film.generation
    }

    /// `target`, held at the film's last frame once its length is known.
    pub fn clamp(&self, target: usize) -> usize {
        match self.source.index().frames {
            Some(frames) => target.min(frames.saturating_sub(1)),
            None => target,
        }
    }

    /// The next refresh shows `frame`.
    pub fn set_target(&self, frame: usize) {
        self.shared.target.store(frame, Ordering::Relaxed);
    }

    pub fn texture(&self) -> glow::Texture {
        self.texture
    }

    /// The texture's transform, once it holds a frame.
    pub fn transform(&self) -> Option<[f32; 16]> {
        self.ready.then_some(self.transform)
    }

    /// Take the newest decoded frame into the texture, binding it to the
    /// active unit's external target. Returns the frame now in it, once
    /// there is one. Call on the GL thread, with the film's unit active.
    pub fn latch(&mut self) -> Option<usize> {
        if self.thread.is_none() {
            // Halted: the texture keeps the frame it has.
            return None;
        }
        let shown = self.shared.shown.load(Ordering::Relaxed);
        if shown == 0 {
            return None;
        }
        // Each frame while the film plays: a frame released to the
        // surface arrives a moment later, so a count alone could miss it.
        let surface_texture = &self.surface_texture;
        let matrix = &self.matrix;
        let mut transform = [0.0; 16];
        let updated = with_context_attached("film", Attach::Permanently, |env, _| {
            env.call_method(
                surface_texture.as_ref(),
                jni_str!("updateTexImage"),
                jni_sig!("()V"),
                &[],
            )?;
            env.call_method(
                surface_texture.as_ref(),
                jni_str!("getTransformMatrix"),
                jni_sig!("([F)V"),
                &[JValue::Object(matrix.as_ref())],
            )?;
            matrix.get_region(env, 0, &mut transform)?;
            // The decoder's timestamp, in nanoseconds (`micros_of`).
            let nanos = env
                .call_method(
                    surface_texture.as_ref(),
                    jni_str!("getTimestamp"),
                    jni_sig!("()J"),
                    &[],
                )?
                .j()?;
            Ok(nanos)
        });
        match updated {
            Ok(nanos) => {
                self.transform = transform;
                if shown > self.latched {
                    self.latched = shown;
                    self.ready = true;
                }
                if !self.ready {
                    return None;
                }
                // A surface without timestamps: the last frame released.
                let released = self.shared.released.load(Ordering::Relaxed);
                if nanos > 0 {
                    Some(frame_of(nanos / 1000, self.film.fps))
                } else {
                    (released != usize::MAX).then_some(released)
                }
            }
            Err(error) => {
                log::warn!("{error}");
                None
            }
        }
    }

    /// Why the decoder gave up, once it has.
    pub fn failure(&self) -> Option<String> {
        self.shared
            .failed
            .lock()
            .ok()
            .and_then(|failed| failed.clone())
    }

    /// Stop decoding, and free the decoder, but keep the texture and the
    /// frame in it, to hold while something else comes up.
    pub fn halt(&mut self) {
        self.join();
    }

    /// Stop decoding and free everything. Call on the GL thread.
    pub fn stop(mut self, gl: &glow::Context) {
        self.join();
        let surface_texture = &self.surface_texture;
        let surface = &self.surface;
        let released = with_context_attached("film", Attach::Permanently, |env, _| {
            env.call_method(surface.as_ref(), jni_str!("release"), jni_sig!("()V"), &[])?;
            env.call_method(
                surface_texture.as_ref(),
                jni_str!("release"),
                jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
        if let Err(error) = released {
            log::warn!("{error}");
        }
        unsafe { gl.delete_texture(self.texture) };
    }

    fn join(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Without the GL context (`stop` wasn't called): at least stop the
        // thread, which owns the codec and the window.
        self.join();
    }
}

/// One frame's bytes from the fetcher, for the decoder run `run`.
struct Packet {
    run: u64,
    frame: usize,
    bytes: Vec<u8>,
}

/// The decoder: owns the codec and the window until the player stops.
fn decode(
    film: &Film,
    source: &Arc<FilmSource>,
    shared: &Arc<Shared>,
    window: Window,
) -> Result<(), String> {
    let codec = Codec::new(film, window)?;
    let mut schedule = Schedule::new(source.index().frames, film.key_every);
    let (sender, packets) = sync_channel::<Packet>(WAITING);
    let run = Arc::new(AtomicU64::new(0));
    let mut waiting: Option<Packet> = None;
    let mut held: Option<(usize, usize)> = None;
    let release = |index: usize, frame: usize, show: bool, schedule: &mut Schedule| {
        codec.release(index, show)?;
        if show {
            schedule.showed(frame);
            shared.released.store(frame, Ordering::Relaxed);
            shared.shown.fetch_add(1, Ordering::Relaxed);
        }
        Ok::<(), String>(())
    };
    while !shared.stop.load(Ordering::Relaxed) {
        if shared.failed.lock().is_ok_and(|failed| failed.is_some()) {
            break;
        }
        let target = shared.target.load(Ordering::Relaxed);
        if target == usize::MAX {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        // The film's length, once its render has started.
        schedule.set_frames(source.index().frames);
        let target = schedule.clamp(target);
        if schedule.needs_seek(target) {
            // Buffers held from before the flush are gone with it.
            held = None;
            waiting = None;
            codec.flush()?;
            let from = schedule.seek(target);
            let this_run = run.fetch_add(1, Ordering::Relaxed) + 1;
            spawn_fetcher(film, source, from, this_run, &run, &sender, shared);
        }
        let this_run = run.load(Ordering::Relaxed);

        // Feed the frames due.
        while let Some(frame) = schedule.wants(target) {
            let packet = match waiting.take() {
                Some(packet) => packet,
                None => match next_packet(&packets, this_run, frame) {
                    Some(packet) => packet,
                    None => break,
                },
            };
            if !codec.queue(&packet.bytes, micros_of(frame, film.fps))? {
                waiting = Some(packet);
                break;
            }
            schedule.fed();
        }

        // Show, drop, or hold what is decoded.
        if let Some((index, frame)) = held {
            match schedule.release(frame, target) {
                Release::Hold => {
                    std::thread::sleep(HOLD_SLEEP);
                    continue;
                }
                decided => {
                    release(index, frame, decided == Release::Show, &mut schedule)?;
                    held = None;
                }
            }
        }
        if let Some((index, micros)) = codec.dequeue(OUTPUT_WAIT_US)? {
            let frame = frame_of(micros, film.fps);
            match schedule.release(frame, target) {
                Release::Hold => held = Some((index, frame)),
                decided => release(index, frame, decided == Release::Show, &mut schedule)?,
            }
        }
    }
    // Stop the fetchers: any still waiting to send see the run change.
    run.fetch_add(1, Ordering::Relaxed);
    drop(packets);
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
    film: &Film,
    source: &Arc<FilmSource>,
    from: usize,
    this_run: u64,
    run: &Arc<AtomicU64>,
    sender: &SyncSender<Packet>,
    shared: &Arc<Shared>,
) {
    let film = film.clone();
    let source = source.clone();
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
            let mut first = true;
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
                    next_read(next, index.ready(), first, film.key_every).map(|end| {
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
                match (source.fetch)(&path, start, stop) {
                    Ok(bytes) => {
                        failures = 0;
                        first = false;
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
                            shared.fail(format!(
                                "reading its stream failed {failures} times: {error}"
                            ));
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(u64::from(failures)));
                    }
                }
            }
        });
    if let Err(error) = spawned {
        failed.fail(format!("no fetcher: {error}"));
    }
}

/// The hardware decoder, configured to draw into the window.
struct Codec {
    codec: *mut AMediaCodec,
    window: *mut ANativeWindow,
}

impl Codec {
    fn new(film: &Film, window: Window) -> Result<Self, String> {
        unsafe {
            let codec = AMediaCodec_createDecoderByType(MIME.as_ptr());
            if codec.is_null() {
                ANativeWindow_release(window.0);
                return Err("no H.264 decoder".into());
            }
            let made = Self {
                codec,
                window: window.0,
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
                AMediaCodec_configure(codec, format, window.0, std::ptr::null_mut(), 0);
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

    fn release(&self, index: usize, show: bool) -> Result<(), String> {
        match unsafe { AMediaCodec_releaseOutputBuffer(self.codec, index, show) } {
            0 => Ok(()),
            code => Err(format!("releasing a frame failed ({code})")),
        }
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        unsafe {
            AMediaCodec_stop(self.codec);
            AMediaCodec_delete(self.codec);
            ANativeWindow_release(self.window);
        }
    }
}
