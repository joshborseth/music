//! What the visuals take from the cover: a palette of vivid colors anchored
//! on the cover's own hues, and a small copy of the picture itself, ready to
//! upload to the GPU.
//!
//! The palette is picked in OKLCH (lightness, chroma, hue in the OKLab
//! space), where equal steps look equal: the cover's two or three real
//! hues, by how much of it they cover and by how vivid they are, completed
//! to four with harmonies (a split complement, a triad, the gaps between
//! the cover's own), each pushed to its hue's most vivid color at a
//! lightness that hue carries well, so a pale or grey cover still paints
//! in neon. A black-and-white cover gets a neon set of its own, picked by
//! the cover. Then a hot near-white and a deep shadow, tinted by it.
//!
//! The music moves the palette a little each frame (`Palette::paint`): the
//! harmony turns it, a minor chord cools it, a new chord lights it, a calm
//! part is a touch less neon, and the walk along it (`uPalShift`) drifts.
//!
//! The lab (`apps/tv/visuals-lab/palette.ts`) does exactly the same; keep
//! the two in step (`the_palette_matches_the_lab`).

use std::f32::consts::TAU;
use std::sync::OnceLock;

use super::motion::hash;
use super::music::Music;

pub type Rgb = [f32; 3];

/// The cover's side, in pixels, as the visuals draw it.
pub const COVER_SIDE: usize = 256;
/// Joshify's own green and its neighbor, teal: the palette without a cover.
const JOSHIFY: [Rgb; 2] = [[0.13, 0.83, 0.44], [0.15, 0.85, 0.95]];
/// Hue buckets, 10° each.
const BUCKETS: usize = 36;
/// A pixel counts as colored from this chroma, and fully from the second.
const GREY_CHROMA: f32 = 0.03;
const FULL_CHROMA: f32 = 0.08;
/// Darker pixels' hues are noise.
const DARKEST: f32 = 0.25;
/// Hues the cover holds are at least this many buckets (60°) apart, and
/// each a peak of its own, not the slope of another (a gradient from pink
/// to violet is two colors at its ends, not every hue between)...
const APART: usize = 6;
/// ...and a second holds at least this share of what the first does, a
/// vivid third at least this much (a red title on a grey cover counts).
const SECOND_SHARE: f32 = 0.15;
const VIVID_SHARE: f32 = 0.04;
/// Below this share of colored pixels, the cover is black and white.
const COLORED_SHARE: f32 = 0.01;
/// Each hue is drawn at the lightness where it is most vivid, kept within
/// this range: a blue lifted so it shows on black, a yellow kept off white.
const LIGHTEST: f32 = 0.9;
const DARKEST_VIVID: f32 = 0.55;
/// The hot highlight and the deep shadow: lightness and chroma (OKLCH).
const HOT: [f32; 2] = [0.93, 0.07];
const DEEP: [f32; 2] = [0.22, 0.1];
/// The deep shadow's hue leans this far toward a cool violet (`COOL`).
const DEEP_LEAN: f32 = 0.35;
const COOL: f32 = 270.0 / 360.0;
/// The anchor's shades lean toward this violet as they deepen.
const SHADOW: f32 = 300.0 / 360.0;
/// Neon anchors for a black-and-white cover: pink, cyan, lime, violet,
/// orange, electric blue (OKLCH hues).
const NEON: [f32; 6] = [355.0, 200.0, 135.0, 305.0, 50.0, 265.0];
/// A cover of one hue: its three other colors, in degrees from it, in one
/// of three designed schemes: a neighbor, the complement, and the other
/// neighbor; a split complement and a neighbor; neighbors either side and
/// a warm or cool near-complement.
const SCHEMES: [[f32; 3]; 3] = [
    [55.0, 180.0, -35.0],
    [150.0, 210.0, 40.0],
    [-50.0, 30.0, 165.0],
];

/// The now-playing cover, decoded off the UI thread with the artwork.
pub struct Cover {
    /// The cover's palette (`Palette::paint` makes its colors each frame).
    pub palette: Palette,
    /// `COVER_SIDE` × `COVER_SIDE` RGBA pixels, row by row from the top.
    pub rgba: Vec<u8>,
}

impl Cover {
    pub fn new(image: &image::DynamicImage) -> Self {
        let side = COVER_SIDE as u32;
        let small = image
            .resize_exact(side, side, image::imageops::FilterType::Triangle)
            .to_rgba8();
        let pixels: Vec<Rgb> = small
            .pixels()
            .map(|pixel| [0, 1, 2].map(|channel| f32::from(pixel.0[channel]) / 255.0))
            .collect();
        Self {
            palette: Palette::of(&pixels),
            rgba: small.into_raw(),
        }
    }
}

/// A palette as hues (in turns of the color wheel); `paint` makes the
/// colors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// The anchor, the cover's main hue (`uColorA`), then the second
    /// (`uColorD`), and two accents (`uColorE`, `uColorF`).
    pub hues: [f32; 4],
    /// The deep shadow's hue.
    pub deep: f32,
}

/// What the music does to the palette this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mood {
    /// How far the harmony turns the colors, in turns (`Parts::turn`).
    pub turn: f32,
    /// 1 while the chord is minor; 1 on each change of chord (`Parts`).
    pub minor: f32,
    pub chord_change: f32,
    /// How intense the section is, 0 to 1.
    pub intensity: f32,
    /// The clock that runs faster when the music is busier.
    pub drive: f32,
}

impl Mood {
    pub fn of(music: &Music) -> Self {
        Self {
            turn: music.parts.turn,
            minor: music.parts.minor,
            chord_change: music.parts.chord_change,
            intensity: music.intensity,
            drive: music.drive,
        }
    }
}

/// One frame's colors, for the shaders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Painted {
    /// `uColorA` to `uColorF`, `uColorHot`, `uColorDeep`, by name.
    pub named: [(&'static str, Rgb); 8],
    /// The four vivid colors in order round the color wheel from the
    /// anchor, for `pal` (`uPalette`).
    pub ring: [Rgb; 4],
    /// How far along the palette `pal` starts (`uPalShift`), 0 to 1.
    pub shift: f32,
}

impl Painted {
    /// The anchor, `uColorA`.
    pub fn anchor(&self) -> Rgb {
        self.named[0].1
    }
}

impl Palette {
    /// Joshify's green, its teal, and two colors to complete them.
    pub fn joshify() -> Self {
        Self::from_hues(&JOSHIFY.map(|color| oklch(color)[2]), 0)
    }

    /// The palette of a cover's `pixels`.
    pub fn of(pixels: &[Rgb]) -> Self {
        let mut area = [0.0f32; BUCKETS];
        let mut vivid = [0.0f32; BUCKETS];
        // Each bucket's hues as a sum of directions, weighed by area, so a
        // run's mean hue is the cover's own, not a rounded one.
        let mut way = [[0.0f32; 2]; BUCKETS];
        let mut light = 0.0f32;
        for pixel in pixels {
            let [l, a, b] = oklab(*pixel);
            light += l;
            let chroma = a.hypot(b);
            if chroma < GREY_CHROMA || l < DARKEST {
                continue;
            }
            let hue = (b.atan2(a) / TAU).rem_euclid(1.0);
            let bucket = ((hue * BUCKETS as f32) as usize).min(BUCKETS - 1);
            // How much of the cover, and how vivid: of two hues covering as
            // much, the more vivid leads.
            let weight = smoothstep(GREY_CHROMA, FULL_CHROMA, chroma) * (0.5 + 2.5 * chroma);
            area[bucket] += weight;
            vivid[bucket] += weight * chroma * chroma;
            way[bucket][0] += a / chroma * weight;
            way[bucket][1] += b / chroma * weight;
        }
        let count = pixels.len().max(1) as f32;
        // The same cover always picks the same: seeded by how light it is
        // and which hue leads.
        let lead = first_max(|b| run(&area, b));
        let seed = hash(((light / count) * 64.0) as u32 * 64 + lead as u32);
        let total: f32 = area.iter().sum();
        if total < count * COLORED_SHARE {
            let neon = NEON[(seed % NEON.len() as u32) as usize] / 360.0;
            return Self::from_hues(&[neon], seed >> 8);
        }
        let mean = |center: usize| {
            let (mut x, mut y) = (0.0f32, 0.0f32);
            for b in around(center) {
                x += way[b][0];
                y += way[b][1];
            }
            (y.atan2(x) / TAU).rem_euclid(1.0)
        };
        let mut chosen = vec![lead];
        let free = |chosen: &[usize], b: usize| {
            chosen.iter().all(|c| {
                let d = (b + BUCKETS - c) % BUCKETS;
                d.min(BUCKETS - d) >= APART
            })
        };
        let pick = |chosen: &[usize], weights: &[f32; BUCKETS], share: f32| {
            let mut best: Option<usize> = None;
            let peak = |b: usize| {
                run(weights, b) >= run(weights, (b + 1) % BUCKETS)
                    && run(weights, b) >= run(weights, (b + BUCKETS - 1) % BUCKETS)
            };
            for b in (0..BUCKETS).filter(|b| free(chosen, *b) && peak(*b)) {
                if best.is_none_or(|best| run(weights, b) > run(weights, best)) {
                    best = Some(b);
                }
            }
            best.filter(|b| run(&area, *b) >= run(&area, lead) * share && run(&area, *b) > 0.0)
        };
        // The next hue by area, then the most vivid left, then by area.
        if let Some(b) = pick(&chosen, &area, SECOND_SHARE) {
            chosen.push(b);
        }
        if let Some(b) = pick(&chosen, &vivid, VIVID_SHARE) {
            chosen.push(b);
        }
        if chosen.len() < 3
            && let Some(b) = pick(&chosen, &area, SECOND_SHARE)
        {
            chosen.push(b);
        }
        let hues: Vec<f32> = chosen.into_iter().map(mean).collect();
        Self::from_hues(&hues, seed >> 8)
    }

    /// The cover's own `hues` (one to four, the first the anchor),
    /// completed to four. One hue takes one of `SCHEMES`, by `seed`; more
    /// fill the widest gaps between them, so the set spreads round the
    /// wheel as a designer would.
    fn from_hues(found: &[f32], seed: u32) -> Self {
        let anchor = found[0];
        let mut hues: Vec<f32> = found.iter().take(4).copied().collect();
        if hues.len() == 1 {
            let scheme = SCHEMES[(seed % SCHEMES.len() as u32) as usize];
            let way = if (seed >> 4) & 1 == 0 { 1.0 } else { -1.0 };
            for degrees in scheme {
                hues.push((anchor + way * degrees / 360.0).rem_euclid(1.0));
            }
        }
        while hues.len() < 4 {
            let mut sorted = hues.clone();
            sorted.sort_by(f32::total_cmp);
            let (mut widest, mut at) = (-1.0f32, 0.0f32);
            for (index, hue) in sorted.iter().enumerate() {
                let next = sorted[(index + 1) % sorted.len()];
                let gap = (next - hue).rem_euclid(1.0);
                let gap = if gap == 0.0 { 1.0 } else { gap };
                if gap > widest {
                    widest = gap;
                    at = hue + gap / 2.0;
                }
            }
            hues.push(at.rem_euclid(1.0));
        }
        let deep = anchor + DEEP_LEAN * toward(anchor, COOL);
        Self {
            hues: [hues[0], hues[1], hues[2], hues[3]],
            deep: deep.rem_euclid(1.0),
        }
    }

    /// The colors for this frame of music.
    pub fn paint(&self, mood: &Mood) -> Painted {
        // The harmony turns every hue; a minor chord cools them a little
        // and dims them, a new chord lights them for a moment; a calm part
        // is a touch less neon than a wild one.
        let moved = |hue: f32| {
            let hue = hue + mood.turn;
            // A few degrees at most: more turned a yellow cover lime for
            // every minor chord, another color to the eye.
            let cool = (0.15 * toward(hue, COOL)).clamp(-MINOR_COOL, MINOR_COOL);
            (hue + mood.minor * cool).rem_euclid(1.0)
        };
        let lighter = 1.0 - 0.07 * mood.minor + 0.05 * mood.chord_change;
        let vivid = 0.9 + 0.1 * mood.intensity.clamp(0.0, 1.0);
        let color = |hue: f32| {
            let hue = moved(hue);
            let l = (target_lightness(hue) * lighter).min(0.97);
            from_oklch(l, max_chroma(l, hue) * vivid, hue)
        };
        let fixed = |[l, c]: [f32; 2], hue: f32| {
            let hue = moved(hue);
            from_oklch(l, c.min(max_chroma(l, hue)), hue)
        };
        let [a, d, e, f] = self.hues.map(color);
        // The anchor's deeper shades lean toward violet as they darken, as
        // a painter shades, and far enough that the deepest of a yellow or
        // an orange is a crimson: a darker shade in their own hue is olive
        // or brown, which reads as mud on a screen.
        let shade = |depth: f32, lean: f32| {
            let hue = moved(self.hues[0]);
            let hue = (hue + lean * toward(hue, SHADOW)).rem_euclid(1.0);
            let l = target_lightness(hue) * lighter * depth;
            from_oklch(l, max_chroma(l, hue) * vivid, hue)
        };
        let named = [
            ("uColorA", a),
            ("uColorB", shade(0.8, 0.2)),
            ("uColorC", shade(0.6, 0.45)),
            ("uColorD", d),
            ("uColorE", e),
            ("uColorF", f),
            ("uColorHot", fixed(HOT, self.hues[0])),
            ("uColorDeep", fixed(DEEP, self.deep)),
        ];
        // Round the wheel from the anchor, so `pal` walks through
        // neighbors and never mixes a color with its opposite.
        let mut order = [1usize, 2, 3];
        let from = |index: usize| (self.hues[index] - self.hues[0]).rem_euclid(1.0);
        order.sort_by(|x, y| from(*x).total_cmp(&from(*y)));
        let all = [a, d, e, f];
        Painted {
            named,
            ring: [a, all[order[0]], all[order[1]], all[order[2]]],
            shift: (0.005 * mood.drive + mood.turn).rem_euclid(1.0),
        }
    }
}

/// The most a minor chord cools a hue, in turns (7°).
const MINOR_COOL: f32 = 7.0 / 360.0;

/// The three buckets around `center`.
fn around(center: usize) -> impl Iterator<Item = usize> {
    (0..3).map(move |step| (center + BUCKETS - 1 + step) % BUCKETS)
}

fn run(weights: &[f32; BUCKETS], center: usize) -> f32 {
    around(center).map(|b| weights[b]).sum()
}

/// The first index with the largest `score`.
fn first_max(score: impl Fn(usize) -> f32) -> usize {
    let mut best = 0;
    for b in 1..BUCKETS {
        if score(b) > score(best) {
            best = b;
        }
    }
    best
}

/// The signed shortest way from `hue` to `to`, in turns.
fn toward(hue: f32, to: f32) -> f32 {
    (to - hue + 0.5).rem_euclid(1.0) - 0.5
}

/// Where `hue` is most vivid, kept between `DARKEST_VIVID` and `LIGHTEST`:
/// worked out once for every 5° and read between.
fn target_lightness(hue: f32) -> f32 {
    static TABLE: OnceLock<[f32; 72]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|index| {
            let hue = index as f32 / 72.0;
            let mut best = (0.0f32, 0.5f32);
            for step in 0..70 {
                let l = 0.3 + step as f32 * 0.01;
                let c = max_chroma(l, hue);
                if c > best.0 {
                    best = (c, l);
                }
            }
            best.1.clamp(DARKEST_VIVID, LIGHTEST)
        })
    });
    let at = hue.rem_euclid(1.0) * 72.0;
    let index = (at as usize).min(71);
    let f = at - index as f32;
    table[index] + (table[(index + 1) % 72] - table[index]) * f
}

/// The most chroma `hue` takes at lightness `l` and stays a color a screen
/// can show.
fn max_chroma(l: f32, hue: f32) -> f32 {
    let (mut low, mut high) = (0.0f32, 0.4f32);
    for _ in 0..16 {
        let mid = 0.5 * (low + high);
        if in_gamut(linear_of(l, mid, hue)) {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

fn in_gamut(rgb: Rgb) -> bool {
    rgb.iter()
        .all(|channel| (-1e-4..=1.0 + 1e-4).contains(channel))
}

fn linear_of(l: f32, c: f32, hue: f32) -> Rgb {
    let (a, b) = (c * (hue * TAU).cos(), c * (hue * TAU).sin());
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3,
        -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3,
    ]
}

/// An sRGB color from OKLCH (hue in turns), as the shaders take it.
fn from_oklch(l: f32, c: f32, hue: f32) -> Rgb {
    linear_of(l, c, hue).map(|channel| {
        let channel = channel.clamp(0.0, 1.0);
        if channel <= 0.003_130_8 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// An sRGB color in OKLab: lightness, then a and b.
fn oklab(rgb: Rgb) -> [f32; 3] {
    let [r, g, b] = rgb.map(|channel| {
        if channel <= 0.040_45 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// An sRGB color in OKLCH: lightness, chroma, and hue in turns.
fn oklch(rgb: Rgb) -> [f32; 3] {
    let [l, a, b] = oklab(rgb);
    [l, a.hypot(b), (b.atan2(a) / TAU).rem_euclid(1.0)]
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette_of(pixel: impl Fn(u32, u32) -> [u8; 3]) -> Palette {
        let image = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb(pixel(x, y)));
        Cover::new(&image::DynamicImage::ImageRgb8(image)).palette
    }

    fn still(palette: &Palette) -> Painted {
        palette.paint(&Mood {
            intensity: 1.0,
            ..Mood::default()
        })
    }

    fn degrees(color: Rgb) -> f32 {
        oklch(color)[2] * 360.0
    }

    fn apart(a: f32, b: f32) -> f32 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    /// Chroma as a share of the most the hue takes at its lightness.
    fn vividness(color: Rgb) -> f32 {
        let [l, c, h] = oklch(color);
        c / max_chroma(l, h).max(1e-4)
    }

    #[test]
    fn oklab_round_trips() {
        for color in [[0.9, 0.2, 0.1], [0.1, 0.5, 0.9], [0.5, 0.5, 0.5]] {
            let [l, c, h] = oklch(color);
            let back = from_oklch(l, c, h);
            for (x, y) in back.iter().zip(color) {
                assert!((x - y).abs() < 2e-3, "{back:?} from {color:?}");
            }
        }
    }

    #[test]
    fn a_pale_sky_blue_cover_paints_vivid_blue_and_a_designed_set() {
        // Like "Getting Killed": a pale sky blue washed toward white.
        let palette = palette_of(|x, y| {
            if (x + y) % 5 == 0 {
                [245, 248, 252]
            } else {
                [168, 206, 236]
            }
        });
        let colors = still(&palette);
        let anchor = colors.anchor();
        let cover = oklch([168.0 / 255.0, 206.0 / 255.0, 236.0 / 255.0])[2] * 360.0;
        assert!(apart(degrees(anchor), cover) < 4.0, "{colors:?}");
        // Far more vivid than the cover: near the most the hue takes.
        assert!(oklch(anchor)[1] > 0.12, "{colors:?}");
        for (name, color) in &colors.named[3..6] {
            assert!(vividness(*color) > 0.85, "{name} {colors:?}");
            assert!(
                apart(degrees(*color), degrees(anchor)) > 25.0,
                "{name} {colors:?}"
            );
        }
    }

    #[test]
    fn a_grey_cover_with_a_yellow_title_paints_strong_yellow() {
        // Like "A Kid Named Cudi": black and white, with a yellow-green title
        // (#c8e632) over a tenth of it.
        let palette = palette_of(|x, y| {
            if y < 6 {
                [200, 230, 50]
            } else {
                let grey = ((x * 3 + y) % 200) as u8;
                [grey, grey, grey]
            }
        });
        let title = oklch([200.0 / 255.0, 230.0 / 255.0, 50.0 / 255.0])[2] * 360.0;
        let anchor = still(&palette).anchor();
        assert!(apart(degrees(anchor), title) < 3.0, "{anchor:?}");
        assert!(vividness(anchor) > 0.85, "{anchor:?}");
    }

    #[test]
    fn a_red_and_blue_cover_paints_red_first_and_blue_second() {
        let red = oklch([200.0 / 255.0, 20.0 / 255.0, 30.0 / 255.0])[2] * 360.0;
        let blue = oklch([20.0 / 255.0, 40.0 / 255.0, 210.0 / 255.0])[2] * 360.0;
        let palette = palette_of(|x, _| if x < 40 { [200, 20, 30] } else { [20, 40, 210] });
        let colors = still(&palette);
        assert!(apart(degrees(colors.named[0].1), red) < 3.0, "{colors:?}");
        assert!(apart(degrees(colors.named[3].1), blue) < 3.0, "{colors:?}");
        // The other two fill the widest gaps the pair leaves.
        let filled = [degrees(colors.named[4].1), degrees(colors.named[5].1)];
        for hue in filled {
            assert!(
                apart(hue, red) > 40.0 && apart(hue, blue) > 40.0,
                "{colors:?}"
            );
        }
    }

    #[test]
    fn a_speck_of_another_color_is_not_the_second() {
        // Red, with a blue dot on 2% of it.
        let palette = palette_of(|x, y| {
            if x < 9 && y < 9 {
                [20, 40, 210]
            } else {
                [200, 20, 30]
            }
        });
        // So the red takes one of the schemes for a cover of one hue.
        let second = (palette.hues[1] - palette.hues[0]) * 360.0;
        assert!(
            SCHEMES
                .iter()
                .any(|scheme| apart(second, scheme[0]) < 0.1 || apart(second, -scheme[0]) < 0.1),
            "{palette:?}"
        );
    }

    #[test]
    fn a_vivid_title_on_a_dull_cover_is_one_of_the_colors() {
        // A dull olive cover with a hot pink title over 6% of it.
        let palette = palette_of(|_, y| {
            if y < 4 {
                [255, 40, 160]
            } else {
                [110, 115, 80]
            }
        });
        let pink = oklch([1.0, 40.0 / 255.0, 160.0 / 255.0])[2] * 360.0;
        assert!(
            palette
                .hues
                .iter()
                .any(|hue| apart(hue * 360.0, pink) < 3.0),
            "{palette:?}"
        );
    }

    #[test]
    fn a_dull_color_is_made_strong_in_its_own_hue() {
        // A muted teal, #5a8c8c.
        let palette = palette_of(|_, _| [90, 140, 140]);
        let teal = oklch([90.0 / 255.0, 140.0 / 255.0, 140.0 / 255.0])[2] * 360.0;
        let anchor = still(&palette).anchor();
        assert!(apart(degrees(anchor), teal) < 2.0, "{anchor:?}");
        assert!(vividness(anchor) > 0.85, "{anchor:?}");
    }

    #[test]
    fn the_shades_deepen_leaning_toward_violet() {
        // A yellow cover: its shades go amber, then crimson, never olive
        // or brown.
        let colors = still(&palette_of(|_, _| [250, 210, 20]));
        let [a, b, c] = [colors.named[0].1, colors.named[1].1, colors.named[2].1];
        assert!(
            oklch(b)[0] < oklch(a)[0] && oklch(c)[0] < oklch(b)[0],
            "{colors:?}"
        );
        let toward_violet = |color: Rgb| apart(degrees(a), 300.0) - apart(degrees(color), 300.0);
        assert!(
            toward_violet(b) > 5.0 && toward_violet(c) > toward_violet(b),
            "{colors:?}"
        );
        assert!(apart(degrees(c), degrees(a)) < 90.0, "{colors:?}");
        assert!(vividness(b) > 0.85 && vividness(c) > 0.85, "{colors:?}");
    }

    #[test]
    fn a_grey_cover_paints_in_neon_picked_by_the_cover() {
        let grey = |shift: u32| {
            palette_of(move |x, y| {
                let grey = ((x + y + shift) * 2) as u8;
                [grey, grey, grey]
            })
        };
        let (one, other) = (grey(0), grey(40));
        for palette in [one, other] {
            let colors = still(&palette);
            for (name, color) in &colors.named[..1] {
                assert!(vividness(*color) > 0.85, "{name} {colors:?}");
            }
            assert!(
                NEON.iter()
                    .any(|neon| apart(*neon, palette.hues[0] * 360.0) < 0.5)
            );
        }
        // The same cover always paints the same.
        assert_eq!(grey(0), grey(0));
    }

    #[test]
    fn hot_is_near_white_and_deep_is_dark_both_tinted() {
        let colors = still(&palette_of(|_, _| [200, 20, 30]));
        let [hot, deep] = [colors.named[6].1, colors.named[7].1];
        assert!(oklch(hot)[0] > 0.9 && oklch(hot)[1] > 0.02, "{hot:?}");
        assert!(oklch(deep)[0] < 0.3 && oklch(deep)[1] > 0.05, "{deep:?}");
    }

    #[test]
    fn the_music_turns_cools_and_lights_the_palette() {
        let palette = palette_of(|_, _| [200, 20, 30]);
        let calm = still(&palette);
        let turned = palette.paint(&Mood {
            turn: 1.0 / 3.0,
            intensity: 1.0,
            ..Mood::default()
        });
        assert!((apart(degrees(turned.anchor()), degrees(calm.anchor())) - 120.0).abs() < 3.0);
        assert!(vividness(turned.anchor()) > 0.85);
        let minor = palette.paint(&Mood {
            minor: 1.0,
            intensity: 1.0,
            ..Mood::default()
        });
        assert!(oklch(minor.anchor())[0] < oklch(calm.anchor())[0]);
        assert!(apart(degrees(minor.anchor()), 270.0) < apart(degrees(calm.anchor()), 270.0));
        let chord = palette.paint(&Mood {
            chord_change: 1.0,
            intensity: 1.0,
            ..Mood::default()
        });
        assert!(oklch(chord.anchor())[0] > oklch(calm.anchor())[0]);
    }

    #[test]
    fn the_ring_runs_round_the_wheel_from_the_anchor() {
        let colors = still(&palette_of(|x, _| {
            if x < 40 { [200, 20, 30] } else { [20, 40, 210] }
        }));
        let from = |color: Rgb| (degrees(color) - degrees(colors.ring[0])).rem_euclid(360.0);
        assert_eq!(colors.ring[0], colors.anchor());
        assert!(
            from(colors.ring[1]) < from(colors.ring[2])
                && from(colors.ring[2]) < from(colors.ring[3])
        );
    }

    #[test]
    fn the_palette_matches_the_lab() {
        // The lab's `paletteOf` and `paint` (palette.ts) give these for
        // the same 64 × 64 pixels, moved by the same music.
        let cover = |pixel: fn(u32, u32) -> [u8; 3]| {
            let pixels: Vec<Rgb> = (0..64 * 64)
                .map(|i| pixel(i % 64, i / 64).map(|channel| f32::from(channel) / 255.0))
                .collect();
            Palette::of(&pixels)
        };
        let mood = Mood {
            turn: 0.1,
            minor: 0.5,
            chord_change: 0.3,
            intensity: 0.6,
            drive: 20.0,
        };
        let pale = cover(|x, y| {
            if (x + y) % 5 == 0 {
                [245, 248, 252]
            } else {
                [168, 206, 236]
            }
        });
        let red_blue = cover(|x, _| if x < 40 { [200, 20, 30] } else { [20, 40, 210] });
        let grey = cover(|x, y| {
            let grey = ((x + y) * 2) as u8;
            [grey, grey, grey]
        });
        let expected: [([f32; 4], [Rgb; 3]); 3] = [
            (
                [0.6728, 0.5339, 0.7561, 0.1311],
                [
                    [0.3422, 0.2858, 0.9778],
                    [0.125, 0.727, 0.9587],
                    [0.8857, 0.9032, 1.0],
                ],
            ),
            (
                [0.0738, 0.7391, 0.4064, 0.9064],
                [
                    [0.9543, 0.5423, 0.1058],
                    [0.5489, 0.0931, 0.9506],
                    [1.0, 0.8847, 0.7982],
                ],
            ),
            (
                [0.5556, 0.6944, 0.4722, 0.0972],
                [
                    [0.1125, 0.6697, 0.9506],
                    [0.417, 0.2391, 0.9778],
                    [0.8214, 0.9263, 1.0],
                ],
            ),
        ];
        for (palette, (hues, colors)) in [pale, red_blue, grey].iter().zip(expected) {
            for (got, want) in palette.hues.iter().zip(hues) {
                assert!((got - want).abs() < 2e-3, "{palette:?}");
            }
            let painted = palette.paint(&mood);
            let got = [painted.named[0].1, painted.named[3].1, painted.named[6].1];
            for (got, want) in got.iter().zip(colors) {
                for (x, y) in got.iter().zip(want) {
                    assert!((x - y).abs() < 3e-3, "{got:?} not {want:?}");
                }
            }
            assert!((painted.shift - 0.2).abs() < 1e-4);
        }
    }

    #[test]
    fn without_a_cover_the_palette_is_joshify_green() {
        let colors = still(&Palette::joshify());
        assert!(
            apart(degrees(colors.anchor()), degrees(JOSHIFY[0])) < 2.0,
            "{colors:?}"
        );
        assert!(
            apart(degrees(colors.named[3].1), degrees(JOSHIFY[1])) < 2.0,
            "{colors:?}"
        );
    }
}
