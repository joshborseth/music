//! Montage: the song's own pictures, cut to the beat like a VJ cutting
//! its official video live.
//!
//! The server sends a montage per song (`GET /tv/montage`): key frames of
//! the music video, or the artist's photos and covers when it has none,
//! packed into one JPEG atlas. `MontageAtlas` decodes it off the UI thread;
//! `gpu.rs` uploads it as `uMontage` (texture unit 9) and draws the scene
//! (`shaders/montage.glsl`) only once the song playing has one.
//!
//! `Cutter` decides, once a frame, which picture shows and how: hard cuts
//! on the beat, a bar apart in a verse (two in the calmest music, with a
//! slow pan and zoom across the picture, Ken Burns), half a bar apart in a
//! chorus and the two bars after a drop lands, which go through the
//! busiest pictures, so the drums move a wall that stays; every beat
//! through a fill, the climax, and a build's last two bars, every half
//! beat over its last beat. Graphics (pixel art, liner notes: `showing`)
//! stay off the main wall. Dark, calm
//! pictures suit calm music and busy, bright ones the loudest, as the
//! server measured them. The shader hangs the picture in a room as a wall
//! of screens; each cut also picks how finely the wall is tiled (one big
//! screen in calm music, a wall of them as it gets busier) and its look:
//! the camera square on or at an angle (a section keeps one), the picture
//! pushed out of the wall in relief, or a mosaic of different pictures.
//!
//! It follows the server's choreography too (`cues.rs`): it cuts on the
//! frame a build lands, slams through the busiest pictures every half beat
//! in strobe bars and every beat through the climax, and leaves the
//! flashing to the screen (`motion::Screen`) whenever the screen flashes:
//! no cut lights up in a strobe bar, near a landing, or on a drop, so the
//! two together stay within three bright flashes a second.
//!
//! The lab (`visuals-lab/montage.ts`) works out the same.

use crate::catalog::{Montage, MontageSource};

use super::cues::FAR;
use super::motion::{hash, unit};
use super::music::Music;

/// The looks `montage.glsl` knows, in its numbering: the camera square on
/// the wall or at an angle to it, the picture pushed out in relief, a
/// mosaic of different pictures.
pub const FRONT: f32 = 0.0;
pub const ANGLED: f32 = 1.0;
pub const RELIEF: f32 = 2.0;
pub const MOSAIC: f32 = 3.0;

/// Cuts never come closer than this, in seconds, whatever the tempo.
const SHORTEST_CUT: f32 = 0.16;
/// A cut lights the picture up at most this often: a flash a third of a
/// second apart at the most (photosensitivity).
const FLASH_EVERY: f32 = 0.34;
/// Beats of cutting at every half beat after a drop lands.
const BURST_BEATS: f32 = 8.0;
/// A landing at least this big (`Cues::landed`) bursts like a drop.
const BIG_LANDING: f32 = 0.5;

/// Whether the screen strobes now (`motion::Screen`, the same test): the
/// cuts then go dark-to-dark and leave the flashing to it.
fn strobing(music: &Music) -> bool {
    let t = ((music.ceiling - 0.35) / (0.9 - 0.35)).clamp(0.0, 1.0);
    music.parts.cue.strobe && t * t * (3.0 - 2.0 * t) > 0.3
}

/// A song's montage, decoded: RGB pixels for the GPU and what the cutter
/// needs to know about each picture.
pub struct MontageAtlas {
    pub video_id: String,
    pub width: u32,
    pub height: u32,
    /// `width` × `height` RGBA, row by row from the top.
    pub rgba: Vec<u8>,
    pub columns: u32,
    pub rows: u32,
    /// A cell's width over its height: 16:9 for a video, 1 for covers.
    pub cell_aspect: f32,
    pub pictures: Vec<Picture>,
}

/// What the cutter knows about one picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub brightness: f32,
    /// Where it stands among the montage's pictures, 0 (the darkest, the
    /// calmest) to 1.
    pub bright_rank: f32,
    pub busy_rank: f32,
    /// How much it shows (`showing`; 1 until measured from its pixels), and
    /// where that stands among the montage's.
    pub showing: f32,
    pub show_rank: f32,
}

impl MontageAtlas {
    /// Decode the server's montage and its JPEG; an error if they don't fit.
    pub fn decode(montage: &Montage, jpeg: &[u8]) -> Result<Self, String> {
        let image = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
            .map_err(|error| error.to_string())?
            .into_rgba8();
        let (width, height) = (image.width(), image.height());
        if width != montage.columns * montage.cell_width
            || height != montage.rows * montage.cell_height
            || montage.frames.is_empty()
            || montage.frames.len() > (montage.columns * montage.rows) as usize
        {
            return Err(format!(
                "a {width}×{height} atlas for {} pictures in {}×{} cells of {}×{}",
                montage.frames.len(),
                montage.columns,
                montage.rows,
                montage.cell_width,
                montage.cell_height
            ));
        }
        let rgba = image.into_raw();
        let mut pictures = pictures(montage);
        for (index, picture) in pictures.iter_mut().enumerate() {
            let index = index as u32;
            picture.showing = showing(
                &rgba,
                width,
                index % montage.columns * montage.cell_width,
                index / montage.columns * montage.cell_height,
                montage.cell_width,
                montage.cell_height,
            );
        }
        let shown = ranks(
            &pictures
                .iter()
                .map(|picture| picture.showing)
                .collect::<Vec<f32>>(),
        );
        for (picture, rank) in pictures.iter_mut().zip(shown) {
            picture.show_rank = rank;
        }
        Ok(Self {
            video_id: montage.video_id.clone(),
            width,
            height,
            rgba,
            columns: montage.columns,
            rows: montage.rows,
            cell_aspect: match montage.source {
                MontageSource::Video => montage.cell_width as f32 / montage.cell_height as f32,
                MontageSource::Artist => 1.0,
            },
            pictures,
        })
    }
}

/// How much a picture shows, 0 to 1, from its pixels (`width` across, the
/// picture at `x0`, `y0`, `w` × `h`): less the more of its changes of light
/// are hard edges, and less with few middle tones. A photograph (soft
/// light, faces) shows a lot; a graphic (pixel art, a sheet of text: flat
/// areas between hard edges, mostly paper or black) little, and is kept off
/// the main wall. A blank one (a white card, an empty sky) shows nothing.
pub fn showing(rgba: &[u8], width: u32, x0: u32, y0: u32, w: u32, h: u32) -> f32 {
    let light = |x: u32, y: u32| {
        let i = ((y * width + x) * 4) as usize;
        rgba.get(i..i + 3).map_or(0.0, |p| {
            (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])) / 255.0
        })
    };
    let (mut soft, mut hard, mut middle, mut seen) = (0u32, 0u32, 0u32, 0u32);
    for y in (y0..y0 + h.saturating_sub(2)).step_by(2) {
        for x in (x0..x0 + w.saturating_sub(2)).step_by(2) {
            let here = light(x, y);
            for there in [light(x + 2, y), light(x, y + 2)] {
                let change = (here - there).abs();
                soft += u32::from(change > 0.03);
                hard += u32::from(change > 0.3);
            }
            middle += u32::from((0.12..0.88).contains(&here));
            seen += 1;
        }
    }
    let hardness = hard as f32 / soft.max(1) as f32;
    let middle = middle as f32 / seen.max(1) as f32;
    // A blank frame (a white card, a fade, an empty sky) changes nowhere.
    let detail = (soft as f32 / (2 * seen).max(1) as f32 / 0.08).min(1.0);
    (1.0 - 4.0 * hardness).clamp(0.0, 1.0) * (0.6 + 0.4 * middle) * detail
}

/// Where each value of `values` stands among them, 0 (the least) to 1.
fn ranks(values: &[f32]) -> Vec<f32> {
    let last = (values.len().max(2) - 1) as f32;
    values
        .iter()
        .map(|mine| values.iter().filter(|other| *other < mine).count() as f32 / last)
        .collect()
}

/// Each picture's light and its ranks among the montage's.
pub fn pictures(montage: &Montage) -> Vec<Picture> {
    let rank = |value: fn(&crate::catalog::MontageFrame) -> f32| {
        ranks(&montage.frames.iter().map(value).collect::<Vec<f32>>())
    };
    let bright = rank(|frame| frame.brightness);
    let busy = rank(|frame| frame.busyness);
    montage
        .frames
        .iter()
        .enumerate()
        .map(|(index, frame)| Picture {
            brightness: frame.brightness,
            bright_rank: bright[index],
            busy_rank: busy[index],
            showing: 1.0,
            show_rank: 1.0,
        })
        .collect()
}

/// One cut: the picture, how the camera moves across it, and its grade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub picture: usize,
    /// `Music::time` when it came on.
    pub at: f32,
    /// Seconds the camera takes from `from` to `to` (x, y, zoom).
    pub length: f32,
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// How hard it lands, 0 to 1: lights up and punches in.
    pub strength: f32,
    pub look: f32,
    /// How finely the wall of screens is tiled: 1 (one screen) to 3.
    pub grid: f32,
    /// The pictures on the two wing screens, left and right: the next best
    /// after `picture`, so a graphic shows there only when nothing else can.
    pub wings: [usize; 2],
}

impl Cut {
    /// The camera at `time`: x, y (in the picture's units) and zoom.
    pub fn camera(&self, time: f32) -> [f32; 3] {
        let t = ((time - self.at) / self.length.max(0.1)).clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        [0, 1, 2].map(|i| self.from[i] + (self.to[i] - self.from[i]) * eased)
    }
}

/// The montage's uniforms for one frame (`montage.glsl`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MontageShot {
    /// Columns, rows, pictures, a cell's aspect.
    pub grid: [f32; 4],
    /// The picture showing and the one before: index, x, y, zoom.
    pub a: [f32; 4],
    pub b: [f32; 4],
    /// Seconds since the cut, how hard it landed, the look, the grid.
    pub cut: [f32; 4],
    /// The wing screens' pictures: the left and right of the picture
    /// showing, then of the one before.
    pub mix: [f32; 4],
    /// How much the light of the picture showing and of the one before is
    /// raised or lowered, so every picture grades at about the same level;
    /// then half a texel of the atlas in a cell's units, across and down.
    pub tone: [f32; 4],
}

/// Decides each frame which picture shows: see the module's notes.
pub struct Cutter {
    seed: u32,
    current: Option<Cut>,
    previous: Option<Cut>,
    recent: Vec<usize>,
    cuts: u32,
    last_beats: f32,
    burst_until: f32,
    /// When a cut or the screen last flashed bright.
    last_flash: f32,
    /// The choreography's seconds since its latest landing, last frame: it
    /// falls back to 0 on the frame a landing lands.
    last_since: f32,
    song: Option<String>,
}

impl Default for Cutter {
    fn default() -> Self {
        Self::new()
    }
}

impl Cutter {
    pub fn new() -> Self {
        Self {
            seed: 1,
            current: None,
            previous: None,
            recent: Vec::new(),
            cuts: 0,
            last_beats: 0.0,
            burst_until: f32::NEG_INFINITY,
            last_flash: f32::NEG_INFINITY,
            last_since: FAR,
            song: None,
        }
    }

    /// A random number for this cut, 0 to 1, the same each time the song
    /// plays.
    fn random(&self, salt: u32) -> f32 {
        unit(
            hash(self.seed)
                .wrapping_add(self.cuts.wrapping_mul(7919))
                .wrapping_add(salt),
        ) as f32
    }

    /// How many beats apart cuts come now; none while the music stops: a
    /// bar in a verse, half a bar in a chorus or after a drop (two bars in
    /// the calmest music), so the drums move a wall that stays; faster only
    /// where the music asks, every beat through a fill, the climax, and a
    /// build's last two bars, every half beat in strobe bars and a build's
    /// last beat. Counts too quick for their seconds (a tempo counted
    /// double) are doubled.
    fn pace(&self, music: &Music) -> Option<f32> {
        if music.parts.stop > 0.5 {
            return None;
        }
        let beat = music.beat_seconds.max(0.2);
        let left = music.parts.cue.until / beat;
        let mut pace = if strobing(music) || left < 1.0 {
            0.5
        } else if music.parts.fill > 0.5 || music.parts.cue.climax > 0.0 || left < 8.0 {
            1.0
        } else if music.beats < self.burst_until || music.intensity > 0.6 || music.drop > 0.25 {
            2.0
        } else if music.intensity > 0.2 {
            4.0
        } else {
            8.0
        };
        // A tempo counted double (hip-hop read at 175) halves every
        // count: outside a build's last two bars a picture holds 0.9
        // seconds or more, or 0.45 in strobe bars, fills and the climax.
        let least = if left < 8.0 {
            0.0
        } else if pace < 2.0 {
            0.45
        } else {
            0.9
        };
        while pace * beat < least {
            pace *= 2.0;
        }
        Some(pace)
    }

    /// This frame's shot of `atlas`, cutting when the beat says to.
    pub fn update(&mut self, music: &Music, atlas: &MontageAtlas) -> MontageShot {
        if self.song.as_deref() != Some(atlas.video_id.as_str()) {
            *self = Self {
                seed: atlas
                    .video_id
                    .bytes()
                    .fold(17u32, |sum, byte| hash(sum ^ u32::from(byte))),
                song: Some(atlas.video_id.clone()),
                last_beats: music.beats,
                ..Self::new()
            };
        }
        // A build's landing (the choreography's latest landing starting
        // over) or a drop: the screen flashes on it, and a big one bursts.
        let cue = &music.parts.cue;
        let landing = cue.since < self.last_since;
        self.last_since = cue.since;
        if music.drop_landed || landing {
            self.last_flash = music.time;
        }
        if music.drop_landed || (landing && cue.landed >= BIG_LANDING) {
            self.burst_until = music.beats + BURST_BEATS;
        }
        let since_cut = self
            .current
            .map_or(f32::INFINITY, |cut| music.time - cut.at);
        let crossed = self.pace(music).is_some_and(|pace| {
            (music.beats / pace).floor() != (self.last_beats / pace).floor()
                && music.beats > self.last_beats
        });
        // Long past its pace (no beat heard), a picture moves on anyway.
        let stale = since_cut > 12.0 && music.parts.stop < 0.5;
        // A landing cuts on its frame, however lately the last cut came.
        if self.current.is_none()
            || landing
            || ((crossed || music.drop_landed || stale) && since_cut >= SHORTEST_CUT)
        {
            self.cut(music, atlas);
        }
        self.last_beats = music.beats;
        self.shot(music, atlas)
    }

    fn cut(&mut self, music: &Music, atlas: &MontageAtlas) {
        let count = atlas.pictures.len();
        if count == 0 {
            return;
        }
        let burst = music.beats < self.burst_until;
        let intensity = music.intensity.clamp(0.0, 1.0);
        let strobe = strobing(music);
        // A burst, a landing, a strobe bar, and the climax cut through the
        // busiest.
        let landing = music.parts.cue.since < 0.1 || music.drop_landed;
        let target = if burst || landing || strobe || music.parts.cue.climax > 0.0 {
            1.0
        } else {
            intensity
        };
        // Pictures shown lately cost more the more lately, so a song of a
        // few pictures still runs through them all.
        let remember = (count / 2).clamp(1, 16);
        let mut costs = Vec::with_capacity(count);
        for (index, picture) in atlas.pictures.iter().enumerate() {
            let fit = (picture.busy_rank - (0.25 + 0.75 * target)).abs()
                + 0.6 * (picture.bright_rank - (0.35 + 0.55 * target)).abs();
            let lately = self
                .recent
                .iter()
                .rev()
                .take(remember)
                .position(|shown| *shown == index)
                .map_or(0.0, |ago| 2.0 - ago as f32 / remember as f32);
            // A graphic (pixel art, liner notes) only on the small screens.
            let graphic = 5.0 * (0.55 - picture.showing).max(0.0)
                + 2.0 * (1.0 - picture.show_rank / 0.3).max(0.0);
            costs.push(1.5 * fit + lately + graphic + 0.3 * self.random(index as u32 + 1));
        }
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| costs[*a].total_cmp(&costs[*b]));
        let best = order[0];
        let wing = |n: usize| order.get(n).copied().unwrap_or(best);
        let wings = [wing(1), wing(2)];
        let pace = self.pace(music).unwrap_or(4.0);
        let calm = pace >= 4.0;
        let length = (pace * music.beat_seconds.max(0.2)).max(0.5);
        let zoom_from = if calm {
            1.05 + 0.1 * self.random(101)
        } else {
            1.12 + 0.08 * self.random(101)
        };
        let zoom_to = if calm {
            zoom_from + 0.12 + 0.1 * self.random(102)
        } else {
            zoom_from + 0.03
        };
        // The camera stays inside the picture: half of what the zoom hides.
        let reach =
            |zoom: f32, salt: u32| (self.random(salt) * 2.0 - 1.0) * (1.0 - 1.0 / zoom) * 0.5;
        let from = [reach(zoom_from, 103), reach(zoom_from, 104), zoom_from];
        let to = [reach(zoom_to, 105), reach(zoom_to, 106), zoom_to];
        // The cut lights up only when the screen isn't flashing: not in a
        // strobe bar, not just before a landing (the cues know it's
        // coming), and not on a landing or a drop, which set `last_flash`.
        let flash = music.time - self.last_flash >= FLASH_EVERY
            && !strobe
            && music.parts.cue.until >= FLASH_EVERY;
        if flash {
            self.last_flash = music.time;
        }
        let strength = if !flash {
            0.0
        } else if burst {
            1.0
        } else {
            (0.25 + 0.75 * intensity) * if calm { 0.4 } else { 1.0 }
        };
        let group = music.section.map_or(0, |section| section.group);
        let base = if hash(self.seed ^ group.wrapping_mul(31)).is_multiple_of(2) {
            FRONT
        } else {
            ANGLED
        };
        let look = if burst {
            [RELIEF, MOSAIC, ANGLED, FRONT][(self.cuts % 4) as usize]
        } else if intensity > 0.6 {
            match self.cuts % 6 {
                2 => RELIEF,
                5 => MOSAIC,
                _ => base,
            }
        } else if intensity > 0.4 && self.cuts % 5 == 4 {
            RELIEF
        } else {
            base
        };
        // One big screen in calm music, a wall of them as it gets busier,
        // the finest through a burst; a build tiles it finer as it winds
        // up, for its screens to close like blinds.
        let cue = &music.parts.cue;
        let winding = if cue.until < FAR { cue.build } else { 0.0 };
        let grid = if burst || pace <= 2.0 || winding > 0.6 {
            3.0
        } else if intensity > 0.4 || winding > 0.2 {
            2.0
        } else {
            1.0
        };
        self.previous = self.current;
        self.current = Some(Cut {
            picture: best,
            at: music.time,
            length,
            from,
            to,
            strength,
            look,
            grid,
            wings,
        });
        self.recent.push(best);
        if self.recent.len() > 32 {
            self.recent.remove(0);
        }
        self.cuts = self.cuts.wrapping_add(1);
    }

    fn shot(&self, music: &Music, atlas: &MontageAtlas) -> MontageShot {
        let Some(current) = self.current else {
            return MontageShot::default();
        };
        let previous = self.previous.unwrap_or(current);
        let camera = |cut: &Cut| {
            let [x, y, zoom] = cut.camera(music.time);
            [cut.picture as f32, x, y, zoom]
        };
        let intensity = music.intensity.clamp(0.0, 1.0);
        // Each picture's light is evened out toward the same level, a little
        // brighter the louder the music.
        let target = 0.33 + 0.05 * intensity;
        let gain = |cut: &Cut| {
            let light = atlas
                .pictures
                .get(cut.picture)
                .map_or(target, |picture| picture.brightness);
            (target / light.max(0.03)).clamp(0.45, 2.6)
        };
        MontageShot {
            grid: [
                atlas.columns as f32,
                atlas.rows as f32,
                atlas.pictures.len() as f32,
                atlas.cell_aspect,
            ],
            a: camera(&current),
            b: camera(&previous),
            cut: [
                music.time - current.at,
                current.strength,
                current.look,
                current.grid,
            ],
            mix: [
                current.wings[0] as f32,
                current.wings[1] as f32,
                previous.wings[0] as f32,
                previous.wings[1] as f32,
            ],
            tone: [
                gain(&current),
                gain(&previous),
                0.5 * atlas.columns as f32 / atlas.width as f32,
                0.5 * atlas.rows as f32 / atlas.height as f32,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::music::Parts;
    use super::*;
    use crate::catalog::MontageFrame;

    fn montage(frames: &[(f32, f32)]) -> Montage {
        Montage {
            video_id: "song".to_owned(),
            source: MontageSource::Video,
            music_video_id: Some("video".to_owned()),
            columns: 8,
            rows: frames.len().div_ceil(8) as u32,
            cell_width: 320,
            cell_height: 180,
            frames: frames
                .iter()
                .map(|(brightness, busyness)| MontageFrame {
                    seconds: Some(1.0),
                    color: [*brightness; 3],
                    brightness: *brightness,
                    busyness: *busyness,
                })
                .collect(),
            atlas_path: "/tv/montage.jpg?videoId=song".to_owned(),
        }
    }

    fn atlas(frames: &[(f32, f32)]) -> MontageAtlas {
        let montage = montage(frames);
        MontageAtlas {
            video_id: montage.video_id.clone(),
            width: montage.columns * 320,
            height: montage.rows * 180,
            rgba: Vec::new(),
            columns: montage.columns,
            rows: montage.rows,
            cell_aspect: 16.0 / 9.0,
            pictures: pictures(&montage),
        }
    }

    fn music(beats: f32, intensity: f32) -> Music {
        Music {
            time: beats * 0.5,
            dt: 1.0 / 60.0,
            drive: 0.0,
            beats,
            bar: (beats / 4.0).fract(),
            beat_pulse: 0.0,
            bar_pulse: 0.0,
            kick: 0.0,
            accent: 0.0,
            bands: [0.0; 4],
            levels: [0.0; 8],
            energy: intensity,
            tension: 0.0,
            drop: 0.0,
            intensity,
            ceiling: 1.0,
            beat_seconds: 0.5,
            on_beat: false,
            on_downbeat: false,
            drop_landed: false,
            surge: false,
            section: None,
            live: true,
            analyzed: true,
            parts: Parts::default(),
        }
    }

    /// The beats (to the nearest 60th of a beat) at which `cutter` cuts
    /// while `shape` gives the music.
    fn cuts_over(
        atlas: &MontageAtlas,
        beats: f32,
        shape: impl Fn(f32) -> Music,
    ) -> (Cutter, Vec<f32>) {
        let mut cutter = Cutter::new();
        let mut cuts = Vec::new();
        for step in 0..(beats * 30.0) as u32 {
            let before = cutter.cuts;
            cutter.update(&shape(step as f32 / 30.0), atlas);
            if cutter.cuts != before {
                cuts.push(step as f32 / 30.0);
            }
        }
        (cutter, cuts)
    }

    fn mixed_atlas() -> MontageAtlas {
        let frames: Vec<(f32, f32)> = (0..24)
            .map(|i| ((i % 6) as f32 / 6.0 + 0.05, (i % 4) as f32 / 4.0 + 0.1))
            .collect();
        atlas(&frames)
    }

    #[test]
    fn a_photograph_shows_more_than_a_graphic_or_a_blank_card() {
        // Soft light across the picture, and big flat blocks of black and
        // white (pixel art).
        let (w, h) = (64u32, 36u32);
        let mut photo = Vec::new();
        let mut blocks = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let soft =
                    (40.0 + 150.0 * (x as f32 / w as f32) + 30.0 * (y as f32 * 0.3).sin()) as u8;
                photo.extend_from_slice(&[soft, soft, soft, 255]);
                let block = if (x / 8 + y / 8) % 2 == 0 { 20 } else { 235 };
                blocks.extend_from_slice(&[block, block, block, 255]);
            }
        }
        let blank = vec![228u8; (w * h * 4) as usize];
        let photo = showing(&photo, w, 0, 0, w, h);
        let graphic = showing(&blocks, w, 0, 0, w, h);
        // A white card shows nothing.
        let blank = showing(&blank, w, 0, 0, w, h);
        assert!(
            photo > 0.7 && graphic < 0.3 && blank < 0.05,
            "{photo} {graphic} {blank}"
        );
    }

    #[test]
    fn ranks_pictures_by_light_and_detail() {
        let pictures = pictures(&montage(&[(0.1, 0.9), (0.5, 0.1), (0.3, 0.5)]));
        assert_eq!(pictures[0].bright_rank, 0.0);
        assert_eq!(pictures[1].bright_rank, 1.0);
        assert_eq!(pictures[2].bright_rank, 0.5);
        assert_eq!(pictures[0].busy_rank, 1.0);
        assert_eq!(pictures[1].busy_rank, 0.0);
    }

    #[test]
    fn cuts_on_the_bar_in_a_verse_and_the_half_bar_in_a_chorus() {
        let atlas = mixed_atlas();
        let (_, calm) = cuts_over(&atlas, 16.0, |beats| music(beats, 0.3));
        // The first picture at once, then one each bar.
        assert_eq!(calm, vec![0.0, 4.0, 8.0, 12.0]);
        let (_, intense) = cuts_over(&atlas, 8.0, |beats| music(beats, 0.9));
        assert_eq!(intense, vec![0.0, 2.0, 4.0, 6.0]);
        // Through the climax and a fill, every beat.
        let (_, climax) = cuts_over(&atlas, 4.0, |beats| {
            let mut music = music(beats, 0.9);
            music.parts.cue.climax = 1.0;
            music
        });
        assert_eq!(climax, vec![0.0, 1.0, 2.0, 3.0]);
        // A tempo counted double (a third of a second a beat): a chorus
        // holds each picture a bar, not under a second.
        let (_, doubled) = cuts_over(&atlas, 8.0, |beats| {
            let mut music = music(beats, 0.9);
            music.beat_seconds = 0.34;
            music.time = beats * 0.34;
            music
        });
        assert_eq!(doubled, vec![0.0, 4.0]);
    }

    #[test]
    fn a_build_tightens_to_every_beat_then_every_half_beat() {
        let atlas = mixed_atlas();
        // A build landing at beat 12 (half a second a beat), in a verse.
        let (_, cuts) = cuts_over(&atlas, 12.0, |beats| {
            let mut music = music(beats, 0.3);
            music.parts.cue.until = (12.0 - beats) * 0.5;
            music
        });
        assert_eq!(
            cuts,
            vec![0.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 11.5]
        );
    }

    #[test]
    fn a_drop_cuts_on_its_frame_then_every_half_bar() {
        let atlas = mixed_atlas();
        // In a verse, a drop lands between beats.
        let (cutter, cuts) = cuts_over(&atlas, 16.0, |beats| {
            let mut music = music(beats, 0.3);
            music.drop_landed = (beats - 2.5).abs() < 1e-3;
            music
        });
        assert_eq!(cuts, vec![0.0, 2.5, 4.0, 6.0, 8.0, 10.0, 12.0]);
        // Two bars of half bars, then a bar again.
        assert!(cutter.burst_until > 10.0 && cutter.burst_until < 11.0);
    }

    #[test]
    fn cuts_on_the_frame_a_build_lands_and_leaves_the_flash_to_the_screen() {
        let atlas = mixed_atlas();
        // A build lands 2.4 beats in (between beats, past the shortest cut).
        let landing = 2.4;
        let shape = |beats: f32| {
            let mut music = music(beats, 0.6);
            let at = beats * 0.5;
            let land = landing * 0.5;
            if at < land {
                music.parts.cue.until = land - at;
            } else {
                music.parts.cue.since = at - land;
                music.parts.cue.landed = 1.0;
            }
            music
        };
        let mut cutter = Cutter::new();
        let mut landed_with = None;
        for step in 0..(8.0 * 60.0) as u32 {
            let beats = step as f32 / 60.0;
            let before = cutter.cuts;
            let shot = cutter.update(&shape(beats), &atlas);
            if cutter.cuts != before && (beats - landing).abs() < 1.0 / 60.0 {
                landed_with = Some(shot.cut[1]);
            }
        }
        // It cut on that frame, without lighting up, and the landing burst.
        assert_eq!(landed_with, Some(0.0));
        assert!(cutter.burst_until > landing);
    }

    #[test]
    fn cuts_and_the_screen_flash_bright_at_most_three_times_a_second() {
        use super::super::cues::Cues;
        use super::super::motion::Screen;
        let atlas = mixed_atlas();
        for bpm in [90.0f32, 128.0, 174.0] {
            let beat = 60.0 / bpm;
            let mut cutter = Cutter::new();
            let mut flashes = Vec::new();
            let (mut cut_flashes, mut screen_flashes) = (0, 0);
            let mut screen_bright = false;
            // Strobe bars, landings every two bars, fills, a drop, the
            // climax: everything that flashes, at 60 frames a second.
            for step in 0..(30.0 * 60.0) as u32 {
                let time = step as f32 / 60.0;
                let beats = time / beat;
                let mut music = music(beats, 0.95);
                music.time = time;
                music.beat_seconds = beat;
                let bar = (beats / 4.0).floor() as i32;
                let land = |at: f32| (at / (8.0 * beat)).floor() * 8.0 * beat;
                music.parts.cue = Cues {
                    strobe: bar % 4 >= 2,
                    climax: if bar >= 16 { 1.0 } else { 0.0 },
                    since: time - land(time),
                    landed: 1.0,
                    until: land(time) + 8.0 * beat - time,
                    strength: 1.0,
                    ..Cues::default()
                };
                music.parts.fill = if bar % 8 == 7 { 1.0 } else { 0.0 };
                music.drop_landed = step == 600;
                music.drop = if step >= 600 {
                    0.9 * (-(time - 10.0) / 2.0).exp()
                } else {
                    0.0
                };
                let before = cutter.cuts;
                let shot = cutter.update(&music, &atlas);
                if cutter.cuts != before && shot.cut[1] > 0.0 {
                    flashes.push(time);
                    cut_flashes += 1;
                }
                let bright = Screen::new(&music, [1.0, 0.4, 0.2]).flash[0] > 0.25;
                if bright && !screen_bright {
                    flashes.push(time);
                    screen_flashes += 1;
                }
                screen_bright = bright;
            }
            assert!(
                cut_flashes > 10 && screen_flashes > 10,
                "{bpm} BPM: {cut_flashes} {screen_flashes}"
            );
            flashes.sort_by(f32::total_cmp);
            for (index, at) in flashes.iter().enumerate() {
                let within = flashes[index..].iter().filter(|t| **t < at + 1.0).count();
                assert!(
                    within <= 3,
                    "{bpm} BPM: {within} flashes from {at}: {flashes:?}"
                );
            }
        }
    }

    #[test]
    fn holds_while_the_music_stops() {
        let atlas = mixed_atlas();
        let (_, cuts) = cuts_over(&atlas, 8.0, |beats| {
            let mut music = music(beats, 0.9);
            music.parts.stop = if beats >= 4.0 { 1.0 } else { 0.0 };
            music
        });
        assert_eq!(cuts, vec![0.0, 2.0]);
    }

    #[test]
    fn calm_music_gets_dark_pictures_and_loud_music_busy_ones() {
        // Half dark and calm, half bright and busy.
        let frames: Vec<(f32, f32)> = (0..16)
            .map(|i| {
                let step = i as f32 * 0.005;
                if i % 2 == 0 {
                    (0.05 + step, 0.05 + step)
                } else {
                    (0.5 + step, 0.85 + step)
                }
            })
            .collect();
        let atlas = atlas(&frames);
        let shown = |intensity: f32| {
            let mut cutter = Cutter::new();
            (0..6)
                .map(|cut| {
                    let shot = cutter.update(&music(cut as f32 * 8.0 + 0.01, intensity), &atlas);
                    shot.a[0] as usize
                })
                .collect::<Vec<usize>>()
        };
        assert!(
            shown(0.1).iter().all(|index| index % 2 == 0),
            "{:?}",
            shown(0.1)
        );
        assert!(
            shown(0.95).iter().all(|index| index % 2 == 1),
            "{:?}",
            shown(0.95)
        );
    }

    #[test]
    fn runs_through_the_pictures_before_showing_one_again() {
        let atlas = mixed_atlas();
        let (cutter, _) = cuts_over(&atlas, 24.0, |beats| music(beats, 0.9));
        let shown = &cutter.recent;
        assert_eq!(shown.len(), 12);
        for (index, picture) in shown.iter().enumerate() {
            let earlier = &shown[index.saturating_sub(8)..index];
            assert!(!earlier.contains(picture), "{shown:?}");
        }
    }

    #[test]
    fn the_camera_stays_inside_the_picture() {
        let atlas = mixed_atlas();
        let mut cutter = Cutter::new();
        for step in 0..2000 {
            let shot = cutter.update(
                &music(step as f32 / 20.0, (step % 300) as f32 / 300.0),
                &atlas,
            );
            for camera in [shot.a, shot.b] {
                let [_, x, y, zoom] = camera;
                let room = (1.0 - 1.0 / zoom) * 0.5 + 1e-4;
                assert!(
                    zoom >= 1.0 && x.abs() <= room && y.abs() <= room,
                    "{camera:?}"
                );
            }
            assert!(shot.cut[3] >= 1.0 && shot.cut[3] <= 3.0);
        }
    }

    #[test]
    fn decodes_an_atlas_and_refuses_one_that_does_not_fit() {
        let montage = montage(&[(0.2, 0.3), (0.4, 0.5)]);
        let image = image::RgbImage::from_pixel(640, 180, image::Rgb([200, 30, 60]));
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let mut fits = montage.clone();
        fits.columns = 2;
        let atlas = MontageAtlas::decode(&fits, &jpeg).unwrap();
        assert_eq!(
            (atlas.width, atlas.height, atlas.rgba.len()),
            (640, 180, 640 * 180 * 4)
        );
        assert!((atlas.cell_aspect - 16.0 / 9.0).abs() < 1e-6);
        assert!(MontageAtlas::decode(&montage, &jpeg).is_err());
    }
}
