//! What the visuals take from the cover: real cover swatches extracted in
//! OKLCH (lightness, chroma, hue in the OKLab space), including true
//! silver/chrome/charcoal neutrals on monochrome or sparse-accent covers,
//! plus a small copy of the picture itself ready to upload to the GPU.
//!
//! No synthetic complementary, triadic, or rainbow hues are ever invented
//! off the cover. A monochrome cover stays crisp silver/chrome/obsidian;
//! a single-hue cover with neutrals pairs its cover hue with its real
//! silver/white neutrals and tonal shades; a multi-hue cover uses its
//! real hues directly.
//!
//! The music moves the palette gently each frame (`Palette::paint`):
//! subtle luminance, contrast, and tight harmony breathing (`MAX_TURN`)
//! that never leave the cover's own palette.
//!
//! The lab (`apps/tv/visuals-lab/palette.ts`) does exactly the same; keep
//! the two in step (`the_palette_matches_the_lab`).

use std::f32::consts::TAU;

use super::music::Music;

pub type Rgb = [f32; 3];

/// An OKLCH color: `[lightness, chroma, hue_in_turns]`.
pub type Oklch = [f32; 3];

/// The cover's side, in pixels, as the visuals draw it.
pub const COVER_SIDE: usize = 256;
/// Joshify's own green and its neighbor, teal: the palette without a cover.
const JOSHIFY: [Rgb; 2] = [[0.13, 0.83, 0.44], [0.15, 0.85, 0.95]];
/// Hue buckets, 10° each.
const BUCKETS: usize = 36;
/// A pixel counts as colored from this chroma, and fully from the second.
const GREY_CHROMA: f32 = 0.025;
const FULL_CHROMA: f32 = 0.07;
/// Darker pixels' hues are noise.
const DARKEST: f32 = 0.12;
/// Real chromatic peaks are at least this many buckets (40°) apart, and
/// each a local peak...
const APART: usize = 4;
/// ...with a second holding at least this share of lead area, and a
/// vivid accent (like a bright square or logo on monochrome) holding at
/// least `VIVID_SHARE`.
const SECOND_SHARE: f32 = 0.10;
const VIVID_SHARE: f32 = 0.015;
/// Below this weighted share of colored pixels, the cover is monochrome.
const COLORED_SHARE: f32 = 0.008;
/// Pixels below this chroma count toward the cover's neutral tone stats.
const NEUTRAL_CHROMA: f32 = 0.03;
const NEUTRAL_BRIGHT: f32 = 0.65;
const MAX_NEUTRAL_CHROMA: f32 = 0.015;
/// Maximum harmony/minor shift so colors stay strictly on the cover.
const MAX_TURN: f32 = 8.0 / 360.0;
const MINOR_COOL: f32 = 4.0 / 360.0;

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

/// Real cover swatches in OKLCH (`swatches[0]` is `uColorA`, then `D/E/F`),
/// plus `deep` (`uColorDeep`) and `hot` (`uColorHot`). `paint` turns them
/// into sRGB colors each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub swatches: [Oklch; 4],
    pub deep: Oklch,
    pub hot: Oklch,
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
    /// The four cover swatches in order round the wheel from `uColorA`,
    /// for `pal` (`uPalette`).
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
    /// Joshify's green, its teal, and two tonal neighbors to complete them.
    pub fn joshify() -> Self {
        let real = JOSHIFY.map(oklch);
        Self::from_real(&real, 0.0, 0.88, 0.0, 0.0)
    }

    /// The palette of a cover's `pixels`.
    pub fn of(pixels: &[Rgb]) -> Self {
        let mut area = [0.0f32; BUCKETS];
        let mut vivid = [0.0f32; BUCKETS];
        let mut sum_w = [0.0f32; BUCKETS];
        let mut sum_l = [0.0f32; BUCKETS];
        let mut sum_c = [0.0f32; BUCKETS];
        let mut way_x = [0.0f32; BUCKETS];
        let mut way_y = [0.0f32; BUCKETS];
        let mut neutral_count = 0.0f32;
        let mut neutral_a = 0.0f32;
        let mut neutral_b = 0.0f32;
        let mut bright_sum = 0.0f32;
        let mut bright_count = 0.0f32;

        for pixel in pixels {
            let [l, a, b] = oklab(*pixel);
            let chroma = a.hypot(b);
            if chroma < NEUTRAL_CHROMA {
                neutral_count += 1.0;
                neutral_a += a;
                neutral_b += b;
                if l > NEUTRAL_BRIGHT {
                    bright_sum += l;
                    bright_count += 1.0;
                }
            }
            if chroma < GREY_CHROMA || l < DARKEST {
                continue;
            }
            let hue = (b.atan2(a) / TAU).rem_euclid(1.0);
            let bucket = ((hue * BUCKETS as f32) as usize).min(BUCKETS - 1);
            let weight = smoothstep(GREY_CHROMA, FULL_CHROMA, chroma) * (0.5 + 2.5 * chroma);
            let vivid_w = weight * chroma * chroma;
            area[bucket] += weight;
            vivid[bucket] += vivid_w;
            sum_w[bucket] += vivid_w;
            sum_l[bucket] += l * vivid_w;
            sum_c[bucket] += chroma * vivid_w;
            way_x[bucket] += a / chroma * weight;
            way_y[bucket] += b / chroma * weight;
        }

        let count = pixels.len().max(1) as f32;
        let neutral_share = neutral_count / count;
        let bright_neutral_l = if bright_count > 0.0 {
            bright_sum / bright_count
        } else {
            0.88
        };
        let na = if neutral_count > 0.0 {
            neutral_a / neutral_count
        } else {
            0.0
        };
        let nb = if neutral_count > 0.0 {
            neutral_b / neutral_count
        } else {
            0.0
        };
        let nc_raw = na.hypot(nb);
        let nh = if nc_raw < 1e-4 {
            0.0
        } else {
            (nb.atan2(na) / TAU).rem_euclid(1.0)
        };
        let nc = nc_raw.min(MAX_NEUTRAL_CHROMA);

        let total: f32 = area.iter().sum();
        if total < count * COLORED_SHARE {
            return Self {
                swatches: [
                    [0.88, nc.min(0.012), nh],
                    [0.66, nc.min(0.016), nh],
                    [0.42, nc.min(0.014), nh],
                    [0.95, nc.min(0.008), nh],
                ],
                deep: [0.11, nc.min(0.01), nh],
                hot: [0.96, nc.min(0.008), nh],
            };
        }

        let lead = first_max(|b| run(&area, b));
        let cluster = |center: usize| -> Oklch {
            let (mut w, mut l_sum, mut c_sum, mut x, mut y) =
                (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for b in around(center) {
                w += sum_w[b];
                l_sum += sum_l[b];
                c_sum += sum_c[b];
                x += way_x[b];
                y += way_y[b];
            }
            let denom = w.max(1e-6);
            let cov_l = l_sum / denom;
            let cov_c = c_sum / denom;
            let cov_h = (y.atan2(x) / TAU).rem_euclid(1.0);
            let l = cov_l.clamp(0.45, 0.86);
            let ref_l = cov_l.clamp(0.32, 0.9);
            let rel_c = (cov_c / max_chroma(ref_l, cov_h).max(0.02)).clamp(0.0, 1.0);
            let c = max_chroma(l, cov_h) * rel_c.powf(0.72).clamp(0.20, 0.95);
            [l, c, cov_h]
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
        if let Some(b) = pick(&chosen, &area, SECOND_SHARE) {
            chosen.push(b);
        }
        if let Some(b) = pick(&chosen, &vivid, VIVID_SHARE) {
            chosen.push(b);
        }
        if chosen.len() < 4
            && let Some(b) =
                pick(&chosen, &area, SECOND_SHARE).or_else(|| pick(&chosen, &vivid, VIVID_SHARE))
        {
            chosen.push(b);
        }
        let real: Vec<Oklch> = chosen.into_iter().map(cluster).collect();
        Self::from_real(&real, neutral_share, bright_neutral_l, nh, nc)
    }

    /// Completes 1 to 4 extracted cover swatches using only real cover
    /// neutrals (silver/chrome/white) and tight tonal variants within the
    /// cover's own hue family.
    fn from_real(
        real: &[Oklch],
        neutral_share: f32,
        bright_neutral_l: f32,
        nh: f32,
        nc: f32,
    ) -> Self {
        let s0 = real.first().copied().unwrap_or([0.7, 0.15, 0.4]);
        let [l0, c0, h0] = s0;
        let swatches = match real {
            [_] => {
                let h_deep = h0
                    - if is_gold(h0) {
                        12.0 / 360.0
                    } else {
                        10.0 / 360.0
                    };
                if neutral_share > 0.75 {
                    [
                        s0,
                        [bright_neutral_l.clamp(0.80, 0.94), nc.min(0.015), nh],
                        [0.58, nc.min(0.015), nh],
                        clamp_swatch((l0 * 0.82).clamp(0.42, 0.76), c0 * 0.92, h_deep),
                    ]
                } else if neutral_share > 0.40 {
                    [
                        s0,
                        [
                            bright_neutral_l.clamp(0.78, 0.93),
                            (c0 * 0.12).min(0.025),
                            h0,
                        ],
                        clamp_swatch((l0 * 0.72).clamp(0.36, 0.68), c0 * 0.92, h_deep),
                        clamp_swatch((l0 * 1.12).clamp(0.72, 0.92), c0 * 0.75, h0 + 8.0 / 360.0),
                    ]
                } else {
                    [
                        s0,
                        clamp_swatch((l0 * 1.12).clamp(0.72, 0.91), c0 * 0.80, h0 + 10.0 / 360.0),
                        clamp_swatch((l0 * 0.74).clamp(0.38, 0.68), c0 * 0.95, h_deep),
                        clamp_swatch((l0 * 0.90).clamp(0.54, 0.80), c0 * 0.65, h0 + 4.0 / 360.0),
                    ]
                }
            }
            [_, s1] => {
                let [l1, c1, h1] = *s1;
                let h1_deep = h1
                    - if is_gold(h1) {
                        12.0 / 360.0
                    } else {
                        10.0 / 360.0
                    };
                let third = if neutral_share > 0.25 {
                    [bright_neutral_l.clamp(0.78, 0.92), 0.018, nh]
                } else {
                    clamp_swatch((l0 * 1.12).clamp(0.72, 0.91), c0 * 0.78, h0 + 8.0 / 360.0)
                };
                [
                    s0,
                    *s1,
                    third,
                    clamp_swatch((l1 * 0.74).clamp(0.38, 0.68), c1 * 0.92, h1_deep),
                ]
            }
            [_, s1, s2] => {
                let fourth = if neutral_share > 0.20 {
                    [bright_neutral_l.clamp(0.78, 0.92), 0.018, nh]
                } else {
                    clamp_swatch((l0 * 1.12).clamp(0.72, 0.91), c0 * 0.78, h0 + 8.0 / 360.0)
                };
                [s0, *s1, *s2, fourth]
            }
            [_, s1, s2, s3, ..] => [s0, *s1, *s2, *s3],
            [] => [s0; 4],
        };
        let deep_c = if neutral_share > 0.75 {
            nc.min(0.015)
        } else {
            (c0 * 0.28).min(0.04)
        };
        let deep_h = if neutral_share > 0.75 { nh } else { h0 };
        // The hot white is the cover's own white where it has one (a
        // tint of the anchor would make Madvillainy's paper white peach),
        // and only a breath of the anchor where it has none.
        let hot = if neutral_share > 0.2 {
            [0.97, nc.min(0.008), nh]
        } else {
            [0.96, (c0 * 0.05).min(0.008), h0]
        };
        Self {
            swatches,
            deep: [0.11, deep_c, deep_h],
            hot,
        }
    }

    /// The colors for this frame of music.
    pub fn paint(&self, mood: &Mood) -> Painted {
        let turn = mood.turn.clamp(-MAX_TURN, MAX_TURN);
        let minor_cool = -MINOR_COOL * mood.minor;
        let moved = |hue: f32| (hue + turn + minor_cool).rem_euclid(1.0);
        let lighter = 1.0 - 0.06 * mood.minor + 0.06 * mood.chord_change;
        let chroma_scale = 0.92 + 0.10 * mood.intensity.clamp(0.0, 1.0);
        let paint_swatch = |[l, c, h]: Oklch| -> Rgb {
            let hue = moved(h);
            let out_l = (l * lighter).clamp(0.05, 0.97);
            let out_c = if c <= 0.025 {
                c
            } else {
                (c * chroma_scale).min(max_chroma(out_l, hue))
            };
            from_oklch(out_l, out_c, hue)
        };
        let fixed = |[l, c, h]: Oklch| -> Rgb {
            let hue = moved(h);
            from_oklch(l, c.min(max_chroma(l, hue)), hue)
        };
        let [a, d, e, f] = self.swatches.map(paint_swatch);
        let shade = |depth: f32, gold_shift: f32| -> Rgb {
            let [l0, c0, h0] = self.swatches[0];
            let shift = if is_gold(h0) {
                gold_shift
            } else {
                gold_shift * 0.35
            };
            let hue = moved(h0 + shift);
            let out_l = (l0 * lighter * depth).clamp(0.08, 0.95);
            let out_c = if c0 <= 0.025 {
                c0
            } else {
                (c0 * chroma_scale * (0.85 + 0.15 * depth)).min(max_chroma(out_l, hue))
            };
            from_oklch(out_l, out_c, hue)
        };
        let named = [
            ("uColorA", a),
            ("uColorB", shade(0.78, -8.0 / 360.0)),
            ("uColorC", shade(0.56, -15.0 / 360.0)),
            ("uColorD", d),
            ("uColorE", e),
            ("uColorF", f),
            ("uColorHot", fixed(self.hot)),
            ("uColorDeep", fixed(self.deep)),
        ];
        let mut order = [1usize, 2, 3];
        let from = |index: usize| (self.swatches[index][2] - self.swatches[0][2]).rem_euclid(1.0);
        order.sort_by(|x, y| from(*x).total_cmp(&from(*y)));
        let all = [a, d, e, f];
        Painted {
            named,
            ring: [a, all[order[0]], all[order[1]], all[order[2]]],
            shift: (0.005 * mood.drive + turn).rem_euclid(1.0),
        }
    }
}

fn is_gold(hue: f32) -> bool {
    let deg = hue.rem_euclid(1.0) * 360.0;
    (60.0..=115.0).contains(&deg)
}

fn clamp_swatch(l: f32, c: f32, hue: f32) -> Oklch {
    let clamped_l = l.clamp(0.32, 0.93);
    let h = hue.rem_euclid(1.0);
    [clamped_l, c.min(max_chroma(clamped_l, h)), h]
}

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
    let h = if a == 0.0 && b == 0.0 {
        0.0
    } else {
        (b.atan2(a) / TAU).rem_euclid(1.0)
    };
    [l, a.hypot(b), h]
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
    fn a_single_hue_cover_stays_within_its_own_hue_family() {
        // Like "Cobra": sky blue and bright white flare, with zero invented
        // orange/magenta/green complements.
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
        assert!(oklch(anchor)[1] > 0.05, "{colors:?}");
        for (name, color) in &colors.named[..6] {
            let [_, c, _] = oklch(*color);
            if c > 0.03 {
                assert!(
                    apart(degrees(*color), cover) <= 20.0,
                    "{name} drifted off-cover: {colors:?}"
                );
            }
        }
    }

    #[test]
    fn a_monochrome_cover_with_one_accent_keeps_accent_plus_chrome() {
        // Like "Madvillainy": ~97% monochrome silver/black/white plus ~3%
        // vivid orange accent.
        let palette = palette_of(|x, y| {
            if x >= 53 && y < 11 {
                [235, 110, 40]
            } else {
                let grey = (((x * 3 + y * 5) % 220) + 20) as u8;
                [grey, grey, grey]
            }
        });
        let orange = oklch([235.0 / 255.0, 110.0 / 255.0, 40.0 / 255.0])[2] * 360.0;
        let colors = still(&palette);
        assert!(apart(degrees(colors.anchor()), orange) < 4.0, "{colors:?}");
        // Silver/white and brushed chrome steel slots stay neutral.
        assert!(oklch(colors.named[3].1)[1] < 0.025, "{colors:?}");
        assert!(oklch(colors.named[4].1)[1] < 0.025, "{colors:?}");
        // Deep shadow stays near-black obsidian, never purple.
        assert!(oklch(colors.named[7].1)[0] < 0.16 && oklch(colors.named[7].1)[1] < 0.025);
    }

    #[test]
    fn a_pure_grey_cover_stays_monochrome_silver_and_charcoal() {
        let grey = |shift: u32| {
            palette_of(move |x, y| {
                let g = (((x + y + shift) * 2) % 240) as u8;
                [g, g, g]
            })
        };
        for palette in [grey(0), grey(40)] {
            let colors = still(&palette);
            for (name, color) in &colors.named {
                assert!(
                    oklch(*color)[1] < 0.03,
                    "{name} invented chroma on B&W cover: {colors:?}"
                );
            }
            assert!(oklch(colors.named[0].1)[0] > oklch(colors.named[7].1)[0]);
        }
        assert_eq!(grey(0), grey(0));
    }

    #[test]
    fn a_multi_hue_cover_captures_its_real_hues_faithfully() {
        let red = oklch([200.0 / 255.0, 20.0 / 255.0, 30.0 / 255.0])[2] * 360.0;
        let blue = oklch([20.0 / 255.0, 40.0 / 255.0, 210.0 / 255.0])[2] * 360.0;
        let palette = palette_of(|x, _| if x < 40 { [200, 20, 30] } else { [20, 40, 210] });
        let colors = still(&palette);
        assert!(apart(degrees(colors.named[0].1), red) < 4.0, "{colors:?}");
        assert!(apart(degrees(colors.named[3].1), blue) < 4.0, "{colors:?}");
        // Every colored swatch stays within ±20° of either red or blue.
        for (name, color) in &colors.named[..6] {
            if oklch(*color)[1] > 0.03 {
                assert!(
                    apart(degrees(*color), red) <= 20.0 || apart(degrees(*color), blue) <= 20.0,
                    "{name} invented a third hue: {colors:?}"
                );
            }
        }
    }

    #[test]
    fn gold_shades_stay_warm_amber_without_fake_violet() {
        let colors = still(&palette_of(|_, _| [245, 200, 40]));
        let [a, b, c] = [colors.named[0].1, colors.named[1].1, colors.named[2].1];
        assert!(oklch(b)[0] < oklch(a)[0] && oklch(c)[0] < oklch(b)[0]);
        assert!(apart(degrees(b), degrees(a)) <= 15.0, "{colors:?}");
        assert!(apart(degrees(c), degrees(a)) <= 20.0, "{colors:?}");
        // Never swings toward violet (300°).
        assert!(apart(degrees(c), 300.0) > 120.0, "{colors:?}");
    }

    #[test]
    fn the_music_modulates_gently_within_cover_hues() {
        let palette = palette_of(|_, _| [200, 20, 30]);
        let calm = still(&palette);
        let huge_turn = palette.paint(&Mood {
            turn: 1.0 / 3.0,
            intensity: 1.0,
            ..Mood::default()
        });
        // Clamped within MAX_TURN (~8°), never rotating 120° off cover.
        assert!(apart(degrees(huge_turn.anchor()), degrees(calm.anchor())) <= 9.0);
        let minor = palette.paint(&Mood {
            minor: 1.0,
            intensity: 1.0,
            ..Mood::default()
        });
        assert!(oklch(minor.anchor())[0] < oklch(calm.anchor())[0]);
        let chord = palette.paint(&Mood {
            chord_change: 1.0,
            intensity: 1.0,
            ..Mood::default()
        });
        assert!(oklch(chord.anchor())[0] > oklch(calm.anchor())[0]);
    }

    #[test]
    fn hot_is_near_white_and_deep_is_dark_both_within_cover_hue() {
        let colors = still(&palette_of(|_, _| [200, 20, 30]));
        let [hot, deep] = [colors.named[6].1, colors.named[7].1];
        assert!(oklch(hot)[0] > 0.92, "{hot:?}");
        assert!(oklch(deep)[0] < 0.2, "{deep:?}");
        assert!(apart(degrees(deep), degrees(colors.anchor())) < 10.0);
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
        let expected: [([Oklch; 4], [Rgb; 3]); 3] = [
            (
                [
                    [0.8341, 0.0661, 0.6728],
                    [0.91, 0.0447, 0.7006],
                    [0.6172, 0.0628, 0.645],
                    [0.7506, 0.0429, 0.6839],
                ],
                [
                    [0.6467, 0.7914, 0.9337],
                    [0.8011, 0.8754, 0.9859],
                    [0.9412, 0.9487, 0.9563],
                ],
            ),
            (
                [
                    [0.5302, 0.2051, 0.0738],
                    [0.45, 0.276, 0.7391],
                    [0.72, 0.16, 0.096],
                    [0.38, 0.1305, 0.7113],
                ],
                [
                    [0.7571, 0.1389, 0.0],
                    [0.2014, 0.0997, 0.8972],
                    [0.9688, 0.9409, 0.9346],
                ],
            ),
            (
                [
                    [0.88, 0.0, 0.0],
                    [0.66, 0.0, 0.0],
                    [0.42, 0.0, 0.0],
                    [0.95, 0.0, 0.0],
                ],
                [
                    [0.8307, 0.8307, 0.8307],
                    [0.5632, 0.5632, 0.5632],
                    [0.9475, 0.9475, 0.9475],
                ],
            ),
        ];
        for (palette, (swatches, colors)) in [pale, red_blue, grey].iter().zip(expected) {
            for (got, want) in palette.swatches.iter().zip(swatches) {
                for (x, y) in got.iter().zip(want) {
                    assert!((x - y).abs() < 2e-3, "{palette:?} vs {swatches:?}");
                }
            }
            let painted = palette.paint(&mood);
            let got = [painted.named[0].1, painted.named[3].1, painted.named[6].1];
            for (got, want) in got.iter().zip(colors) {
                for (x, y) in got.iter().zip(want) {
                    assert!((x - y).abs() < 3e-3, "{got:?} not {want:?}");
                }
            }
            assert!((painted.shift - 0.12222).abs() < 1e-4);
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
