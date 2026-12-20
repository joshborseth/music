//! `music-film`: renders a whole song's visuals ahead of time, on this
//! computer's GPU, with the TV's own engine, as raw frames for a video.
//!
//! It is the lab's loop (`lab.rs`: the song's samples through the same
//! scope and FFT, its analysis through the same `Listener`, scenes picked
//! by the same `Director`) with the real `Renderer` drawing each frame, as
//! `mod.rs` does on the TV, into a framebuffer of our own on a headless
//! EGL context (`egl.rs`). Frames go to stdout as RGBA, top row first, for
//! ffmpeg; or, for reviews, a few of them to PNG files.
//!
//! ```sh
//! cargo build --release -p music-tv --features film --example music-film
//! music-film --pcm song.f32 --analysis song.json --cover cover.jpg \
//!   | ffmpeg -f rawvideo -pix_fmt rgba -s 1920x1080 -r 60 -i - … out.mp4
//! ```
//!
//! Song time: frame `k` shows the song at exactly `k / fps` seconds (the
//! listener reads the timeline no time ahead: the TV picks each frame for
//! the moment it reaches the screen, `film.rs`), counted from the song's
//! start whatever `--start` is; the frames written are those
//! with `start <= k / fps < end` (`--start` is rounded to the nearest
//! frame). The listener and the director always run from the song's start,
//! so the scenes picked match a whole film; drawing starts `WARMUP` seconds
//! before the first frame written, so trails and simulations have run.
//!
//! With `--script`, which says what the film is told beyond the song's
//! analysis, its lyrics are drawn into it (`words/`), and the line along
//! the bottom that shows how far the song is, with or without lyrics.
//!
//! The scenes are drawn bare: no fade-in, no shade for the app's words, not even the light
//! one it always keeps (`Quality::Film`): the TV puts its own over the film.

mod egl;
pub(super) mod shaders;
mod script;
mod words;
mod yuv;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Instant;

use glow::HasContext;
use serde_json::{Value, json};

use super::director::{self, Director, SCENES, Shot, Showing};
use super::gpu::{Quality, Renderer, Shade};
use super::music::{Listener, Music, Song};
use super::{Cover, Depth, MontageAtlas};
use crate::audio::scope::SCOPE;
use crate::catalog::{Analysis, Montage, Score};

const RATE: u32 = 44_100;
/// Seconds drawn, and not written, before the first frame written.
const WARMUP: f64 = 2.0;
/// Frames read back at once, each into its own pixel buffer, so reading
/// one never waits for the GPU to finish the frame just drawn.
const IN_FLIGHT: usize = 3;
/// Seconds of the song handed to the scope ahead of the frame's time, as
/// a TV's audio output holds them, so the spectrum's window is centred on
/// the frame's own moment.
const SCOPE_AHEAD: f64 = 0.1;
/// The size the TV's artwork is decoded at for the visuals (`ui.rs`).
const HERO_PIXELS: u32 = 720;

const USAGE: &str = "usage: music-film --pcm <f32le mono 44100 Hz> --analysis <json> \
[--cover <image>] [--depth <png>] [--montage <atlas.jpg> --montage-meta <json>] \
[--width 1920] [--height 1080] [--fps 60] [--start <s>] [--end <s>] [--gpu <nvidia-smi index>] \
[--quality film|live] [--format rgba|nv12] [--scene <Name>] [--seed <n>] [--song-id <id>] \
[--script <json>] [--png <dir> --at <t1,t2,…>] [--values <file.json>] [--shaders <dir>] [--list-gpus] [--version]";

enum Failure {
    /// The reader of our frames went away.
    Pipe,
    Error(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Error(error)
    }
}

/// Run `music-film` with its arguments (the program's name left out).
/// Returns the exit code.
pub fn run(args: Vec<String>) -> i32 {
    if args.iter().any(|arg| arg == "--version") {
        // The film cache's key: changes with anything that changes a picture.
        println!("{}", env!("MUSIC_FILM_VERSION"));
        return 0;
    }
    match main(args) {
        Ok(()) => 0,
        Err(Failure::Pipe) => 3,
        Err(Failure::Error(error)) => {
            eprintln!("film: error: {error}");
            1
        }
    }
}

struct Options {
    pcm: PathBuf,
    analysis: PathBuf,
    cover: Option<PathBuf>,
    depth: Option<PathBuf>,
    montage: Option<PathBuf>,
    montage_meta: Option<PathBuf>,
    /// What the film is told, its lyrics above all (`script.rs`).
    script: Option<PathBuf>,
    width: u32,
    height: u32,
    fps: f64,
    start: f64,
    end: Option<f64>,
    gpu: Option<usize>,
    quality: Quality,
    /// Frames as NV12 (`yuv.rs`) instead of RGBA.
    yuv: bool,
    scene: Option<usize>,
    seed: Option<u32>,
    song_id: Option<String>,
    png: Option<PathBuf>,
    /// The song times to save as PNGs, as typed (for the files' names).
    at: Vec<(String, f64)>,
    values: Option<PathBuf>,
    list_gpus: bool,
    /// Shader files read at run time (`shaders.rs`).
    shaders: Option<PathBuf>,
}

fn parse(args: Vec<String>) -> Result<Options, String> {
    let mut options = Options {
        pcm: PathBuf::new(),
        analysis: PathBuf::new(),
        cover: None,
        depth: None,
        montage: None,
        montage_meta: None,
        script: None,
        width: 1920,
        height: 1080,
        fps: 60.0,
        start: 0.0,
        end: None,
        gpu: std::env::var("FILM_GPU")
            .ok()
            .and_then(|gpu| gpu.trim().parse().ok()),
        quality: Quality::Film,
        yuv: false,
        scene: None,
        seed: None,
        song_id: None,
        png: None,
        at: Vec::new(),
        values: None,
        list_gpus: false,
        shaders: None,
    };
    let (mut pcm, mut analysis) = (None, None);
    let mut args = args.into_iter();
    fn number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, String> {
        value
            .trim()
            .parse()
            .map_err(|_| format!("{flag}: not a number: {value}"))
    }
    while let Some(flag) = args.next() {
        if flag == "--list-gpus" {
            options.list_gpus = true;
            continue;
        }
        if flag == "-h" || flag == "--help" {
            return Err(USAGE.to_owned());
        }
        let value = args
            .next()
            .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
        match flag.as_str() {
            "--pcm" => pcm = Some(PathBuf::from(value)),
            "--analysis" => analysis = Some(PathBuf::from(value)),
            "--cover" => options.cover = Some(value.into()),
            "--depth" => options.depth = Some(value.into()),
            "--montage" => options.montage = Some(value.into()),
            "--montage-meta" => options.montage_meta = Some(value.into()),
            "--script" => options.script = Some(value.into()),
            "--width" => options.width = number(&flag, &value)?,
            "--height" => options.height = number(&flag, &value)?,
            "--fps" => options.fps = number(&flag, &value)?,
            "--start" => options.start = number(&flag, &value)?,
            "--end" => options.end = Some(number(&flag, &value)?),
            "--gpu" => options.gpu = Some(number(&flag, &value)?),
            "--seed" => options.seed = Some(number(&flag, &value)?),
            "--song-id" => options.song_id = Some(value),
            "--quality" => {
                options.quality = match value.as_str() {
                    "film" => Quality::Film,
                    "live" => Quality::Live,
                    other => return Err(format!("--quality: film or live, not {other}")),
                }
            }
            "--format" => {
                options.yuv = match value.as_str() {
                    "rgba" => false,
                    "nv12" => true,
                    other => return Err(format!("--format: rgba or nv12, not {other}")),
                }
            }
            "--scene" => {
                let found = SCENES
                    .iter()
                    .position(|spec| spec.name.eq_ignore_ascii_case(&value));
                options.scene = Some(found.ok_or_else(|| {
                    let names: Vec<&str> = SCENES.iter().map(|spec| spec.name).collect();
                    format!("--scene: no scene {value}; there are {}", names.join(", "))
                })?);
            }
            "--png" => options.png = Some(value.into()),
            "--at" => {
                for time in value.split(',').filter(|time| !time.trim().is_empty()) {
                    options
                        .at
                        .push((time.trim().to_owned(), number("--at", time)?));
                }
            }
            "--values" => options.values = Some(value.into()),
            "--shaders" => options.shaders = Some(value.into()),
            _ => return Err(format!("unknown option {flag}\n{USAGE}")),
        }
    }
    if options.list_gpus {
        return Ok(options);
    }
    options.pcm = pcm.ok_or_else(|| format!("--pcm is needed\n{USAGE}"))?;
    options.analysis = analysis.ok_or_else(|| format!("--analysis is needed\n{USAGE}"))?;
    if options.width == 0 || options.height == 0 || options.width > 8192 || options.height > 8192 {
        return Err("--width and --height: 1 to 8192".to_owned());
    }
    if !(options.fps > 0.0 && options.fps <= 240.0) {
        return Err("--fps: above 0, at most 240".to_owned());
    }
    if options.montage.is_some() != options.montage_meta.is_some() {
        return Err("--montage and --montage-meta go together".to_owned());
    }
    if options.png.is_some() != !options.at.is_empty() {
        return Err("--png and --at go together".to_owned());
    }
    Ok(options)
}

fn read(path: &PathBuf, what: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{what} {}: {error}", path.display()))
}

/// The cover as the TV decodes it for the visuals (`images.rs`): its middle
/// square, at most `HERO_PIXELS` a side, then `Cover::new`.
fn cover(bytes: &[u8]) -> Result<Cover, String> {
    let image = image::load_from_memory(bytes).map_err(|error| format!("cover: {error}"))?;
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    let image = if width == height {
        image
    } else {
        image.crop_imm((width - side) / 2, (height - side) / 2, side, side)
    };
    let image = if image.width() > HERO_PIXELS {
        image.thumbnail(HERO_PIXELS, HERO_PIXELS)
    } else {
        image
    };
    Ok(Cover::new(&image))
}

/// The GPU to draw on, then the next ones to try: `wanted`, which is
/// `nvidia-smi`'s index of an NVIDIA GPU (an EGL device's index when there
/// is no `nvidia-smi`), or else the NVIDIA GPU with the most free memory,
/// then the other GPUs, software last.
fn choose(devices: &[egl::GpuDevice], wanted: Option<usize>) -> Result<Vec<usize>, String> {
    let nvidia = nvidia_gpus();
    let mapped = map_nvidia(devices, &nvidia);
    if let Some(wanted) = wanted {
        if nvidia.is_empty() {
            if wanted >= devices.len() {
                return Err(format!(
                    "--gpu {wanted}: there are {} EGL devices (see --list-gpus)",
                    devices.len()
                ));
            }
            return Ok(vec![wanted]);
        }
        return match mapped.iter().find(|(_, gpu)| gpu.index == wanted) {
            Some((device, _)) => Ok(vec![*device]),
            None => Err(format!(
                "--gpu {wanted}: nvidia-smi has no GPU {wanted} that EGL can draw on (see --list-gpus)"
            )),
        };
    }
    let mut order: Vec<usize> = (0..devices.len()).collect();
    let rank = |index: &usize| {
        let free = mapped
            .iter()
            .find(|(device, _)| device == index)
            .map(|(_, gpu)| gpu.free);
        (
            devices[*index].software(),
            !devices[*index].nvidia(),
            std::cmp::Reverse(free.unwrap_or(0)),
            *index,
        )
    };
    order.sort_by_key(rank);
    Ok(order)
}

/// The GL renderer EGL device `device` draws with (`NVIDIA P104-100/PCIe/SSE2`).
fn renderer_name(device: &egl::GpuDevice) -> Option<String> {
    let context = egl::Headless::new(device).ok()?;
    let gl = unsafe { glow::Context::from_loader_function_cstr(egl::Headless::proc_address) };
    let name = unsafe { gl.get_parameter_string(glow::RENDERER) };
    drop(context);
    Some(name)
}

/// Which EGL device each `nvidia-smi` GPU is. NVIDIA's EGL devices carry
/// no DRM file or PCI address, and their order need not be `nvidia-smi`'s,
/// so they are matched by name (the renderer is `nvidia-smi`'s name and
/// `/PCIe/SSE2`); GPUs of the same name are taken in order.
fn map_nvidia<'a>(
    devices: &[egl::GpuDevice],
    nvidia: &'a [NvidiaGpu],
) -> Vec<(usize, &'a NvidiaGpu)> {
    if nvidia.is_empty() {
        return Vec::new();
    }
    let mut free: Vec<(usize, String)> = devices
        .iter()
        .filter(|device| device.nvidia())
        .filter_map(|device| Some((device.index, renderer_name(device)?)))
        .collect();
    let mut mapped = Vec::new();
    for gpu in nvidia {
        let at = free.iter().position(|(_, renderer)| {
            renderer == &gpu.name || renderer.starts_with(&format!("{}/", gpu.name))
        });
        if let Some(at) = at {
            mapped.push((free.remove(at).0, gpu));
        }
    }
    mapped
}

/// One of NVIDIA's GPUs, as `nvidia-smi` lists it.
struct NvidiaGpu {
    index: usize,
    name: String,
    /// Free memory, in MiB.
    free: u64,
}

/// NVIDIA's GPUs in `nvidia-smi`'s order; none without it.
fn nvidia_gpus() -> Vec<NvidiaGpu> {
    let Ok(output) = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=index,memory.free,name",
            "--format=csv,noheader,nounits",
        ])
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, ',').map(str::trim);
            Some(NvidiaGpu {
                index: fields.next()?.parse().ok()?,
                free: fields.next()?.parse().ok()?,
                name: fields.next()?.to_owned(),
            })
        })
        .collect()
}

fn list_gpus() -> Result<(), String> {
    let devices = egl::devices()?;
    let nvidia = nvidia_gpus();
    let mapped = map_nvidia(&devices, &nvidia);
    let chosen = choose(&devices, None)?.first().copied();
    for device in &devices {
        let gpu = mapped
            .iter()
            .find(|(index, _)| *index == device.index)
            .map(|(_, gpu)| *gpu);
        // Mesa's devices for NVIDIA's cards can't open them: skip those
        // rather than print Mesa's warnings.
        let renderer = if device.nvidia() || device.software() || device.drm.is_none() {
            renderer_name(device)
        } else {
            None
        };
        eprintln!(
            "film: EGL device {}: {}{}{}{}",
            device.index,
            renderer.as_deref().unwrap_or("(not tried)"),
            device
                .drm
                .as_ref()
                .map_or(String::new(), |drm| format!(", {drm}")),
            gpu.map_or(String::new(), |gpu| format!(
                ", --gpu {} ({} MiB free)",
                gpu.index, gpu.free
            )),
            if Some(device.index) == chosen {
                ", the default"
            } else {
                ""
            },
        );
    }
    Ok(())
}

/// The framebuffer that stands for the TV's screen.
struct Screen {
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
}

impl Screen {
    unsafe fn new(gl: &glow::Context, width: u32, height: u32) -> Result<Self, String> {
        unsafe {
            let texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(
                glow::TEXTURE_2D,
                1,
                glow::RGBA8,
                width as i32,
                height as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            let framebuffer = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!(
                    "the screen's framebuffer is incomplete ({status:#x})"
                ));
            }
            gl.viewport(0, 0, width as i32, height as i32);
            Ok(Self {
                framebuffer,
                texture,
            })
        }
    }
}

/// Reads frames back through pixel buffers, a few frames behind the GPU.
struct Readback {
    buffers: [glow::Buffer; IN_FLIGHT],
    /// The fence and the frame's number, per buffer, oldest first.
    pending: std::collections::VecDeque<(usize, glow::Fence, u64)>,
    next: usize,
    /// What is read: the framebuffer and its size, and whether its rows
    /// run bottom up (the screen's) and are turned over.
    framebuffer: glow::Framebuffer,
    width: u32,
    height: u32,
    flip: bool,
}

impl Readback {
    unsafe fn new(
        gl: &glow::Context,
        framebuffer: glow::Framebuffer,
        (width, height): (u32, u32),
        flip: bool,
    ) -> Result<Self, String> {
        let size = (width * height * 4) as i32;
        let mut buffers = Vec::new();
        for _ in 0..IN_FLIGHT {
            unsafe {
                let buffer = gl.create_buffer()?;
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(buffer));
                gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, size, glow::STREAM_READ);
                buffers.push(buffer);
            }
        }
        unsafe { gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None) };
        Ok(Self {
            buffers: buffers.try_into().map_err(|_| "buffers".to_owned())?,
            pending: Default::default(),
            next: 0,
            framebuffer,
            width,
            height,
            flip,
        })
    }

    /// Start reading frame `frame`. Returns a frame that is done first, if
    /// every buffer was busy.
    unsafe fn start(&mut self, gl: &glow::Context, frame: u64, out: &mut Vec<u8>) -> Option<u64> {
        let done = if self.pending.len() == IN_FLIGHT {
            unsafe { self.finish(gl, out) }
        } else {
            None
        };
        let slot = self.next;
        self.next = (self.next + 1) % IN_FLIGHT;
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.framebuffer));
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.buffers[slot]));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(
                0,
                0,
                self.width as i32,
                self.height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::BufferOffset(0),
            );
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            let fence = gl
                .fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0)
                .expect("a fence");
            gl.flush();
            self.pending.push_back((slot, fence, frame));
        }
        done
    }

    /// Wait for the oldest frame and copy it into `out`, top row first.
    unsafe fn finish(&mut self, gl: &glow::Context, out: &mut Vec<u8>) -> Option<u64> {
        let (slot, fence, frame) = self.pending.pop_front()?;
        let row = self.width as usize * 4;
        let size = row * self.height as usize;
        unsafe {
            while gl.client_wait_sync(fence, glow::SYNC_FLUSH_COMMANDS_BIT, 1_000_000_000)
                == glow::TIMEOUT_EXPIRED
            {}
            gl.delete_sync(fence);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.buffers[slot]));
            let mapped =
                gl.map_buffer_range(glow::PIXEL_PACK_BUFFER, 0, size as i32, glow::MAP_READ_BIT);
            out.clear();
            if mapped.is_null() {
                out.resize(size, 0);
            } else {
                let pixels = std::slice::from_raw_parts(mapped, size);
                if self.flip {
                    // GL's rows run bottom up.
                    for line in pixels.chunks_exact(row).rev() {
                        out.extend_from_slice(line);
                    }
                } else {
                    out.extend_from_slice(pixels);
                }
                gl.unmap_buffer(glow::PIXEL_PACK_BUFFER);
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        }
        Some(frame)
    }
}

/// Writes frames to stdout on its own thread, so the GPU draws the next
/// while ffmpeg takes the last.
struct Output {
    send: Option<mpsc::SyncSender<Vec<u8>>>,
    recycled: mpsc::Receiver<Vec<u8>>,
    broken: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Output {
    /// Frames of `size` bytes.
    fn new(size: usize) -> Self {
        let (send, frames) = mpsc::sync_channel::<Vec<u8>>(2);
        let (recycle, recycled) = mpsc::channel();
        // Enough buffers for the one being filled, two waiting, and the one
        // being written, made once.
        for _ in 0..4 {
            let _ = recycle.send(Vec::with_capacity(size));
        }
        let broken = Arc::new(AtomicBool::new(false));
        let flag = broken.clone();
        let thread = std::thread::spawn(move || {
            let mut stdout = std::io::stdout().lock();
            for frame in frames {
                if stdout.write_all(&frame).is_err() {
                    flag.store(true, Ordering::Relaxed);
                    return;
                }
                let _ = recycle.send(frame);
            }
            if stdout.flush().is_err() {
                flag.store(true, Ordering::Relaxed);
            }
        });
        Self {
            send: Some(send),
            recycled,
            broken,
            thread: Some(thread),
        }
    }

    /// A buffer for the next frame, once the writer has one to spare.
    fn buffer(&self) -> Vec<u8> {
        self.recycled.recv().unwrap_or_default()
    }

    fn write(&self, frame: Vec<u8>) -> Result<(), Failure> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(Failure::Pipe);
        }
        let send = self.send.as_ref().expect("open");
        send.send(frame).map_err(|_| Failure::Pipe)
    }

    fn finish(mut self) -> Result<(), Failure> {
        drop(self.send.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if self.broken.load(Ordering::Relaxed) {
            return Err(Failure::Pipe);
        }
        Ok(())
    }
}

fn main(args: Vec<String>) -> Result<(), Failure> {
    let options = parse(args)?;
    if options.list_gpus {
        return Ok(list_gpus()?);
    }

    // The song.
    let pcm = read(&options.pcm, "--pcm")?;
    let samples: Vec<f32> = pcm
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    drop(pcm);
    let mut analysis: Analysis = serde_json::from_slice(&read(&options.analysis, "--analysis")?)
        .map_err(|error| format!("--analysis: {error}"))?;
    analysis.score = analysis
        .score_image
        .take()
        .and_then(|image| Score::decode(&image));
    let cover = match &options.cover {
        Some(path) => Some(Arc::new(cover(&read(path, "--cover")?)?)),
        None => None,
    };
    let depth = match &options.depth {
        Some(path) => Some(Arc::new(
            Depth::decode(&read(path, "--depth")?)
                .ok_or_else(|| "--depth: not an image".to_owned())?,
        )),
        None => None,
    };
    let montage = match (&options.montage, &options.montage_meta) {
        (Some(atlas), Some(meta)) => {
            let meta: Montage = serde_json::from_slice(&read(meta, "--montage-meta")?)
                .map_err(|error| format!("--montage-meta: {error}"))?;
            Some(Arc::new(
                MontageAtlas::decode(&meta, &read(atlas, "--montage")?)
                    .map_err(|error| format!("--montage: {error}"))?,
            ))
        }
        _ => None,
    };

    let script = match &options.script {
        Some(path) => Some(
            script::Script::parse(&read(path, "--script")?)
                .map_err(|error| format!("--script: {error}"))?,
        ),
        None => None,
    };

    // Which frames.
    let fps = options.fps;
    let duration = samples.len() as f64 / f64::from(RATE);
    let end = options.end.unwrap_or(duration).min(duration);
    let first = (options.start.max(0.0) * fps).round() as u64;
    let last = (end * fps).ceil() as u64; // exclusive
    if last <= first {
        return Err(format!("nothing to draw from {} s to {end} s", options.start).into());
    }
    let total = last - first;
    // PNG mode: only these frames are kept, and nothing is drawn after the last.
    let saves: Vec<(u64, String)> = options
        .at
        .iter()
        .map(|(typed, seconds)| ((seconds * fps).round() as u64, typed.clone()))
        .collect();
    let stop = match options.png {
        Some(_) => saves
            .iter()
            .map(|(frame, _)| frame + 1)
            .max()
            .unwrap_or(first)
            .min(last),
        None => last,
    };
    let draw_from = first.saturating_sub((WARMUP * fps).round() as u64);

    // The GPU.
    let devices = egl::devices()?;
    let mut tried = Vec::new();
    let mut headless = None;
    for index in choose(&devices, options.gpu)? {
        match egl::Headless::new(&devices[index]) {
            Ok(context) => {
                headless = Some(context);
                break;
            }
            Err(error) => tried.push(error),
        }
    }
    let Some(_headless) = headless else {
        return Err(format!("no GLES 3 context: {}", tried.join("; ")).into());
    };
    let gl = unsafe { glow::Context::from_loader_function_cstr(egl::Headless::proc_address) };
    let (width, height) = (options.width, options.height);
    let mut notes = Vec::new();
    if let Some(dir) = &options.shaders {
        let (names, warnings) = shaders::load(dir)?;
        notes.extend(warnings);
        notes.push(format!(
            "--shaders: {} read from {}",
            if names.is_empty() {
                "nothing changed".to_owned()
            } else {
                names.join(", ")
            },
            dir.display()
        ));
    }
    let (mut renderer, report) = Renderer::new_with(&gl, options.quality)
        .map_err(|report| format!("the visuals don't start: {}", report.errors.join("\n")))?;
    eprintln!(
        "film: {width}x{height} {fps} fps {total} frames gpu={}",
        report.renderer
    );
    for note in notes {
        eprintln!("film: {note}");
    }
    // A forced scene that failed to compile is an error, with its logs.
    if let Some(scene) = options.scene
        && !renderer.can_draw(scene)
        && !report.errors.is_empty()
    {
        let spec = &SCENES[scene];
        let files: Vec<&str> = spec
            .shader
            .iter()
            .map(|shader| shader.file)
            .chain(
                spec.layers
                    .iter()
                    .flat_map(|layer| [layer.vertex.file, layer.fragment.file]),
            )
            .collect();
        let own: Vec<&String> = report
            .errors
            .iter()
            .filter(|error| {
                error.starts_with(spec.name) || files.iter().any(|file| error.starts_with(file))
            })
            .collect();
        let errors: Vec<&String> = if own.is_empty() {
            report.errors.iter().collect()
        } else {
            own
        };
        return Err(format!(
            "--scene {} doesn't compile:\n{}",
            spec.name,
            errors
                .iter()
                .map(|error| error.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        )
        .into());
    }
    for error in &report.errors {
        eprintln!("film: warning: left out: {error}");
    }
    let screen = unsafe { Screen::new(&gl, width, height)? };
    let yuv = match options.yuv && options.png.is_none() {
        true => Some(unsafe { yuv::Yuv::new(&gl, width, height)? }),
        false => None,
    };
    let mut readback = unsafe {
        match &yuv {
            Some(yuv) => Readback::new(&gl, yuv.framebuffer, (yuv.width, yuv.height), false)?,
            None => Readback::new(&gl, screen.framebuffer, (width, height), true)?,
        }
    };
    let frame_bytes = match yuv {
        Some(_) => width as usize * height as usize * 3 / 2,
        None => width as usize * height as usize * 4,
    };

    unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(screen.framebuffer)) };
    renderer.set_cover(&gl, cover.as_ref());
    renderer.set_depth(&gl, depth.as_ref());
    // The montage goes up a strip a call, as on the TV: all of it first.
    for _ in 0..64 {
        renderer.set_montage(&gl, montage.as_ref());
    }
    if let Some(scene) = options.scene
        && !renderer.can_draw(scene)
    {
        return Err(format!(
            "--scene {}: it can't draw (a shader failed, or it needs --cover, --depth, or --montage)",
            SCENES[scene].name
        )
        .into());
    }

    let words = match &script {
        Some(script) => {
            let size = (width, height);
            Some(words::Words::new(
                &gl, script, &analysis, &samples, RATE, size,
            )?)
        }
        None => None,
    };

    // The music. The TV seeds each song's picks with its queue entry's id;
    // a film seeds them with the song's id (or `--song-id`, or `--seed`).
    SCOPE.set_rate(RATE);
    SCOPE.set_latency(std::time::Duration::from_secs_f64(SCOPE_AHEAD));
    let song_id = options
        .song_id
        .clone()
        .or_else(|| options.seed.map(|seed| seed.to_string()))
        .unwrap_or_else(|| analysis.video_id.clone());
    let mut listener = Listener::new();
    listener.new_song();
    listener.jump_show_ahead(0.0);
    let mut director = Director::new(options.seed.unwrap_or(0x5eed));
    if let Some(script) = &script {
        listener.set_intensity(script.intensity());
        director.set_plan(script.plan(&analysis.sections));
    }
    let dt = 1.0 / fps;
    let mut written = 0usize;
    let mut forced_age = 0.0f32;
    let forced_seed = options.seed.map_or(0.37, |seed| {
        (super::motion::hash(seed) >> 8) as f32 / (1 << 24) as f32
    });

    let output = options.png.is_none().then(|| Output::new(frame_bytes));
    if let Some(dir) = &options.png {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("--png {}: {error}", dir.display()))?;
    }
    let mut values = Vec::new();
    let mut frame_buffer = Vec::with_capacity(frame_bytes);
    let started = Instant::now();
    let mut last_progress = Instant::now();
    let mut progress_frames = 0u64;
    let mut done = 0u64;
    // The latest frame sent, for one that comes back empty.
    let mut last_frame = Vec::new();

    for k in 0..stop {
        let t = k as f64 * dt;
        // What the device has been handed by now: what has played, and
        // what it holds to play next.
        let until = (((t + SCOPE_AHEAD) * f64::from(RATE)) as usize).min(samples.len());
        if until > written {
            SCOPE.write(&samples[written..until], 1);
            written = until;
        }
        let music = listener.hear(
            dt as f32,
            Some(Song {
                analysis: &analysis,
                seconds: t,
                playing: true,
            }),
        );
        director.set_available(std::array::from_fn(|scene| renderer.can_draw(scene)));
        let mut shot = director.direct(&music, Some(song_id.as_str()));
        let _ = director.take_change();
        if let Some(scene) = options.scene {
            forced_age += dt as f32;
            shot = Shot {
                current: Showing {
                    scene,
                    seed: forced_seed,
                    age: forced_age,
                },
                next: None,
                kind: crate::catalog::TransitionKind::Cut,
            };
        }
        // As on the TV (`mod.rs`): a scene that can't draw shows another,
        // unless it is leaving with its frame frozen.
        let frozen = shot.next.is_some() && renderer.holds_frame(shot.current.scene);
        if !renderer.can_draw(shot.current.scene) && !frozen {
            shot.current.scene = (0..SCENES.len())
                .find(|scene| renderer.can_draw(*scene))
                .unwrap_or(0);
        }
        if shot.next.is_some_and(|(next, _)| {
            !renderer.can_draw(next.scene) || next.scene == shot.current.scene
        }) {
            shot.next = None;
        }
        if k < draw_from {
            continue;
        }
        renderer.release_unused(&shot);
        unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(screen.framebuffer)) };
        renderer.draw(
            &gl,
            &music,
            &mut listener,
            &shot,
            1.0,
            Shade::default(),
            (width, height),
        );
        if let Some(words) = &words {
            let paint = renderer.paint(&music);
            unsafe { words.draw(&gl, screen.framebuffer, t, dt, music.kick, &paint) };
            unsafe { gl.bind_framebuffer(glow::FRAMEBUFFER, Some(screen.framebuffer)) };
        }
        // A draw the driver refused (out of memory, with many renders at
        // once) leaves a black frame: say so, so it isn't taken for the
        // scene's own.
        let refused = unsafe { gl.get_error() };
        if refused != glow::NO_ERROR {
            eprintln!("film: frame {k}: GL error {refused:#x}");
        }
        if options.quality == Quality::Live {
            // A TV keeping up: its scenes grow to their full size.
            renderer.pace(dt as f32, dt as f32);
        }
        if k < first {
            continue;
        }
        match &options.png {
            Some(dir) => {
                for (_, typed) in saves.iter().filter(|(frame, _)| *frame == k) {
                    // A read that comes back empty is read again.
                    let mut pixels = Renderer::read_screen(&gl, (width, height));
                    for _ in 0..3 {
                        if !came_back_empty(&pixels) {
                            break;
                        }
                        eprintln!("film: frame {k} came back empty, reading it again");
                        unsafe { gl.finish() };
                        pixels = Renderer::read_screen(&gl, (width, height));
                    }
                    let name = options.scene.map_or("auto".to_owned(), |scene| {
                        SCENES[scene].name.to_ascii_lowercase()
                    });
                    let path = dir.join(format!("{name}-{typed}.png"));
                    image::save_buffer(&path, &pixels, width, height, image::ColorType::Rgba8)
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                    values.push(json!({
                        "file": path.display().to_string(),
                        "t": t,
                        "frame": k,
                        "music": music_json(&music),
                        "shot": shot_json(&shot),
                    }));
                }
            }
            None => {
                if let Some(yuv) = &yuv {
                    unsafe { yuv.convert(&gl, screen.texture) };
                }
                let mut buffer = std::mem::take(&mut frame_buffer);
                frame_buffer = match unsafe { readback.start(&gl, k, &mut buffer) } {
                    Some(frame) => {
                        done += 1;
                        ship(buffer, output.as_ref(), &mut last_frame, frame)?
                    }
                    None => buffer,
                };
                if options.values.is_some() {
                    values.push(json!({
                        "t": t,
                        "frame": k,
                        "music": music_json(&music),
                        "shot": shot_json(&shot),
                    }));
                }
            }
        }
        progress_frames += 1;
        let now = Instant::now();
        if now.duration_since(last_progress).as_secs_f64() >= 1.0 {
            let rate = progress_frames as f64 / now.duration_since(last_progress).as_secs_f64();
            eprintln!("film: frame {}/{total} {rate:.1} fps", k + 1 - first);
            last_progress = now;
            progress_frames = 0;
        }
    }
    // The frames still in flight.
    if options.png.is_none() {
        loop {
            let mut buffer = std::mem::take(&mut frame_buffer);
            match unsafe { readback.finish(&gl, &mut buffer) } {
                Some(frame) => {
                    frame_buffer = ship(buffer, output.as_ref(), &mut last_frame, frame)?;
                    done += 1;
                }
                None => break,
            }
        }
    }
    if let Some(output) = output {
        output.finish()?;
    }
    let seconds = started.elapsed().as_secs_f64();
    eprintln!(
        "film: done, {} frames in {seconds:.1} s, {:.1} fps",
        if options.png.is_some() {
            values.len() as u64
        } else {
            done
        },
        (stop - draw_from) as f64 / seconds
    );
    if let Some(path) = &options.values {
        let out = json!({
            "videoId": analysis.video_id,
            "fps": fps,
            "scenes": SCENES.iter().map(|spec| spec.name).collect::<Vec<_>>(),
            "words": words.as_ref().map(words::Words::json),
            "frames": values,
        });
        std::fs::write(path, out.to_string())
            .map_err(|error| format!("--values {}: {error}", path.display()))?;
    }
    unsafe {
        gl.delete_framebuffer(screen.framebuffer);
        gl.delete_texture(screen.texture);
    }
    if let Some(yuv) = yuv {
        yuv.delete(&gl);
    }
    if let Some(words) = words {
        words.delete(&gl);
    }
    renderer.delete(&gl);
    Ok(())
}

/// True when a frame read back holds nothing: every byte sampled across
/// it is 0, which no drawn frame is (its alpha is 255; in NV12 black is 16
/// and no color is 128). A GPU shared with other renders gave one back now
/// and then.
fn came_back_empty(pixels: &[u8]) -> bool {
    let step = (pixels.len() / 4096).max(1);
    !pixels.is_empty() && pixels.iter().step_by(step).all(|byte| *byte == 0)
}

/// Send a finished frame to stdout; returns a buffer for the next. A
/// frame that came back empty is sent as the one before it: a repeated
/// frame can't be seen, a blank one is a flash.
fn ship(
    mut pixels: Vec<u8>,
    output: Option<&Output>,
    last: &mut Vec<u8>,
    frame: u64,
) -> Result<Vec<u8>, Failure> {
    if came_back_empty(&pixels) {
        eprintln!("film: frame {frame} came back empty, repeating the one before");
        if last.len() == pixels.len() {
            pixels.copy_from_slice(last);
        }
    } else {
        last.clear();
        last.extend_from_slice(&pixels);
    }
    match output {
        Some(output) => {
            output.write(pixels)?;
            Ok(output.buffer())
        }
        None => Ok(pixels),
    }
}

/// The music's values a frame, as the lab writes them (`lab.rs`).
fn music_json(music: &Music) -> Value {
    json!({
        "time": music.time,
        "dt": music.dt,
        "drive": music.drive,
        "beats": music.beats,
        "bar": music.bar,
        "beatPulse": music.beat_pulse,
        "barPulse": music.bar_pulse,
        "kick": music.kick,
        "accent": music.accent,
        "bands": music.bands,
        "levels": music.levels,
        "energy": music.energy,
        "tension": music.tension,
        "drop": music.drop,
        "intensity": music.intensity,
        "beatSeconds": music.beat_seconds,
        "onBeat": music.on_beat,
        "onDownbeat": music.on_downbeat,
        "dropLanded": music.drop_landed,
        "section": music.section.map(|section| format!("{:?}", section.kind)),
        "parts": {
            "snare": music.parts.snare,
            "hat": music.parts.hat,
            "drums": music.parts.drums,
            "lead": music.parts.lead,
            "melody": music.parts.melody,
            "bass": music.parts.bass,
            "brightness": music.parts.brightness,
            "turn": music.parts.turn,
            "minor": music.parts.minor,
            "chordChange": music.parts.chord_change,
            "stop": music.parts.stop,
            "riser": music.parts.riser,
            "fill": music.parts.fill,
            "repeat": music.parts.repeat,
        },
        "ceiling": music.ceiling,
        "cue": {
            "until": music.parts.cue.until,
            "build": music.parts.cue.build,
            "strength": music.parts.cue.strength,
            "since": music.parts.cue.since,
            "landed": music.parts.cue.landed,
            "climax": music.parts.cue.climax,
            "strobe": music.parts.cue.strobe,
        },
    })
}

/// The director's shot, with the scenes' names.
fn shot_json(shot: &Shot) -> Value {
    json!({
        "scene": shot.current.scene,
        "name": director::SCENES[shot.current.scene].name,
        "seed": shot.current.seed,
        "age": shot.current.age,
        "next": shot.next.map(|(next, progress)| json!({
            "scene": next.scene,
            "name": director::SCENES[next.scene].name,
            "seed": next.seed,
            "age": next.age,
            "progress": progress,
        })),
        "kind": format!("{:?}", shot.kind),
    })
}
