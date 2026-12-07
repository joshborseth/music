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

use super::{BATCH, FilmSource, Release, Schedule, WAITING, frame_of, micros_of, split_frames};
use crate::android_jni::{Attach, Failure, with_context_attached};
use crate::catalog::StageFilm;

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
/// `GL_TEXTURE_EXTERNAL_OES`.
const TEXTURE_EXTERNAL: u32 = 0x8D65;
/// How long the decoder thread waits for a decoded frame each turn.
const OUTPUT_WAIT_US: i64 = 4_000;

/// What the UI thread and the decoder thread share.
struct Shared {
    /// The frame the song's clock is at; `usize::MAX` until it is known.
    target: AtomicUsize,
    /// Frames shown so far.
    shown: AtomicU64,
    stop: AtomicBool,
    /// Why the decoder stopped, once it has.
    failed: Mutex<Option<String>>,
}

/// The window the decoder draws into. ANativeWindow is safe to use from
/// any thread.
struct Window(*mut ANativeWindow);
// SAFETY: see above; the decoder thread owns its reference.
unsafe impl Send for Window {}

/// A song's film playing into an external texture.
pub struct Player {
    film: StageFilm,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    texture: glow::Texture,
    surface_texture: Global<JObject<'static>>,
    surface: Global<JObject<'static>>,
    matrix: Global<JFloatArray<'static>>,
    transform: [f32; 16],
    /// Frames shown when the texture was last updated.
    latched: u64,
    /// The texture has a frame of this film.
    ready: bool,
}

impl Player {
    /// Make the texture and its `SurfaceTexture`, and start decoding.
    /// Call on the GL thread, with the context current.
    pub fn start(gl: &glow::Context, source: &FilmSource) -> Result<Self, String> {
        let film = source.film.clone();
        if film.frames() == 0 {
            return Err("the film has no frames".into());
        }
        let texture = unsafe {
            let texture = gl.create_texture()?;
            let bound = gl.get_parameter_texture(0x8D67); // TEXTURE_BINDING_EXTERNAL_OES
            gl.bind_texture(TEXTURE_EXTERNAL, Some(texture));
            gl.tex_parameter_i32(
                TEXTURE_EXTERNAL,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                TEXTURE_EXTERNAL,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                TEXTURE_EXTERNAL,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                TEXTURE_EXTERNAL,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.bind_texture(TEXTURE_EXTERNAL, bound);
            texture
        };
        let made = with_context_attached("stage film", Attach::Permanently, |env, _| {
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
            shown: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            failed: Mutex::new(None),
        });
        let thread = {
            let shared = shared.clone();
            let film = film.clone();
            let fetch = source.fetch.clone();
            std::thread::Builder::new()
                .name("stage-film".into())
                .spawn(move || {
                    let outcome = decode(&film, &fetch, &shared, window);
                    if let Err(error) = outcome {
                        log::warn!("stage film of {}: {error}", film.video_id);
                        if let Ok(mut failed) = shared.failed.lock() {
                            *failed = Some(error);
                        }
                    }
                })
                .map_err(|error| error.to_string())?
        };
        Ok(Self {
            film,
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

    pub fn frames(&self) -> usize {
        self.film.frames()
    }

    pub fn fps(&self) -> u32 {
        self.film.fps
    }

    pub fn height(&self) -> u32 {
        self.film.height
    }

    /// The song's clock is at `frame`.
    pub fn set_target(&self, frame: usize) {
        self.shared.target.store(frame, Ordering::Relaxed);
    }

    pub fn texture(&self) -> glow::Texture {
        self.texture
    }

    /// Take the newest decoded frame into the texture, binding it to the
    /// active unit's external target. Returns the texture's transform
    /// once it holds a frame. Call on the GL thread.
    pub fn latch(&mut self) -> Option<[f32; 16]> {
        let shown = self.shared.shown.load(Ordering::Relaxed);
        if shown == 0 {
            return None;
        }
        // Each frame while the film plays: a frame released to the
        // surface arrives a moment later, so a count alone could miss it.
        let surface_texture = &self.surface_texture;
        let matrix = &self.matrix;
        let mut transform = [0.0; 16];
        let updated = with_context_attached("stage film", Attach::Permanently, |env, _| {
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
            Ok(())
        });
        match updated {
            Ok(()) => {
                self.transform = transform;
                if shown > self.latched {
                    self.latched = shown;
                    self.ready = true;
                }
            }
            Err(error) => {
                log::warn!("{error}");
                return None;
            }
        }
        self.ready.then_some(self.transform)
    }

    /// Why the decoder gave up, once it has.
    pub fn failure(&self) -> Option<String> {
        self.shared
            .failed
            .lock()
            .ok()
            .and_then(|failed| failed.clone())
    }

    /// Stop decoding and free everything. Call on the GL thread.
    pub fn stop(mut self, gl: &glow::Context) {
        self.join();
        let surface_texture = &self.surface_texture;
        let surface = &self.surface;
        let released = with_context_attached("stage film", Attach::Permanently, |env, _| {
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
    film: &StageFilm,
    fetch: &super::Fetch,
    shared: &Arc<Shared>,
    window: Window,
) -> Result<(), String> {
    let codec = Codec::new(film, window)?;
    let mut schedule = Schedule::new(film.frames(), film.keyframe_every as usize);
    let (sender, packets) = sync_channel::<Packet>(WAITING);
    let run = Arc::new(AtomicU64::new(0));
    let mut waiting: Option<Packet> = None;
    let mut held: Option<(usize, usize)> = None;
    while !shared.stop.load(Ordering::Relaxed) {
        let target = shared.target.load(Ordering::Relaxed);
        if target == usize::MAX {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let target = target.min(schedule.frames() - 1);
        if schedule.needs_seek(target) {
            // Buffers held from before the flush are gone with it.
            held = None;
            waiting = None;
            codec.flush()?;
            let from = schedule.seek(target);
            let this_run = run.fetch_add(1, Ordering::Relaxed) + 1;
            spawn_fetcher(film, fetch, from, this_run, &run, &sender, shared);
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
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                release => {
                    codec.release(index, release == Release::Show)?;
                    if release == Release::Show {
                        schedule.showed(frame);
                        shared.shown.fetch_add(1, Ordering::Relaxed);
                    }
                    held = None;
                }
            }
        }
        if let Some((index, micros)) = codec.dequeue(OUTPUT_WAIT_US)? {
            let frame = frame_of(micros, film.fps);
            match schedule.release(frame, target) {
                Release::Hold => held = Some((index, frame)),
                release => {
                    codec.release(index, release == Release::Show)?;
                    if release == Release::Show {
                        schedule.showed(frame);
                        shared.shown.fetch_add(1, Ordering::Relaxed);
                    }
                }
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

/// Read the film from `from` on, a batch at a time, until the run changes.
fn spawn_fetcher(
    film: &StageFilm,
    fetch: &super::Fetch,
    from: usize,
    this_run: u64,
    run: &Arc<AtomicU64>,
    sender: &SyncSender<Packet>,
    shared: &Arc<Shared>,
) {
    let film = film.clone();
    let fetch = fetch.clone();
    let run = run.clone();
    let sender = sender.clone();
    let shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("stage-fetch".into())
        .spawn(move || {
            let current =
                || run.load(Ordering::Relaxed) == this_run && !shared.stop.load(Ordering::Relaxed);
            let frames = film.frames();
            let mut next = from;
            let mut failures = 0u32;
            while next < frames && current() {
                let end = (next + BATCH).min(frames);
                match fetch(film.offsets[next], film.offsets[end]) {
                    Ok(bytes) => {
                        failures = 0;
                        for (frame, bytes) in
                            (next..end).zip(split_frames(&film.offsets, next, end, &bytes))
                        {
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
                    Err(error) => {
                        failures += 1;
                        log::warn!("stage film: reading frames {next}..{end}: {error}");
                        if failures > 5 {
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(u64::from(failures)));
                    }
                }
            }
        });
    if let Err(error) = spawned {
        log::warn!("stage film: no fetcher: {error}");
    }
}

/// The hardware decoder, configured to draw into the window.
struct Codec {
    codec: *mut AMediaCodec,
    window: *mut ANativeWindow,
}

impl Codec {
    fn new(film: &StageFilm, window: Window) -> Result<Self, String> {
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
