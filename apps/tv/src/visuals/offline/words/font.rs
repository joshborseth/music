//! The letters: reads outlines out of the app's own TrueType fonts
//! (`ui/fonts`) and turns each into a signed distance field, which the
//! shader draws at any size, extrudes into a solid, blurs, or outlines.
//!
//! Only what those fonts need: `glyf` outlines (simple and composite), the
//! format 4 and 12 character maps, and advances. Letters are kerned by
//! their shapes (`Kerning`), which at a third of the screen's height looks
//! better than any table.

use std::collections::HashMap;

/// Texels per em of a distance field.
pub const TEXELS: f32 = 200.0;
/// Room around a letter in its field, in ems: how far out (and in) the
/// distance is known.
pub const ROOM: f32 = 0.14;

pub type Point = [f32; 2];

/// A TrueType font. Sizes are in ems, y up, the baseline at 0.
pub struct Font {
    data: &'static [u8],
    glyf: usize,
    loca: usize,
    hmtx: usize,
    metrics: usize,
    glyphs: usize,
    units: f32,
    characters: usize,
    format: u16,
}

impl Font {
    pub fn parse(data: &'static [u8]) -> Option<Self> {
        let tables = u16_at(data, 4)? as usize;
        let table = |tag: &[u8; 4]| {
            (0..tables).find_map(|index| {
                let at = 12 + 16 * index;
                (data.get(at..at + 4)? == tag).then(|| u32_at(data, at + 8))?
            })
        };
        let head = table(b"head")? as usize;
        // Long offsets only (`indexToLocFormat`), as Inter has.
        if u16_at(data, head + 50)? != 1 {
            return None;
        }
        let cmap = table(b"cmap")? as usize;
        let (characters, format) = (0..u16_at(data, cmap + 2)? as usize)
            .filter_map(|index| {
                let at = cmap + u32_at(data, cmap + 4 + 8 * index + 4)? as usize;
                let format = u16_at(data, at)?;
                matches!(format, 4 | 12).then_some((at, format))
            })
            .max_by_key(|(_, format)| *format)?;
        Some(Self {
            data,
            glyf: table(b"glyf")? as usize,
            loca: table(b"loca")? as usize,
            hmtx: table(b"hmtx")? as usize,
            metrics: u16_at(data, table(b"hhea")? as usize + 34)? as usize,
            glyphs: u16_at(data, table(b"maxp")? as usize + 4)? as usize,
            units: f32::from(u16_at(data, head + 18)?),
            characters,
            format,
        })
    }

    /// The glyph of `character`; none when the font lacks it.
    pub fn glyph(&self, character: char) -> Option<u16> {
        let code = character as u32;
        let (data, at) = (self.data, self.characters);
        let glyph = if self.format == 12 {
            (0..u32_at(data, at + 12)? as usize).find_map(|group| {
                let at = at + 16 + 12 * group;
                let (first, last) = (u32_at(data, at)?, u32_at(data, at + 4)?);
                (first..=last)
                    .contains(&code)
                    .then(|| Some((u32_at(data, at + 8)? + code - first) as u16))?
            })?
        } else {
            let code = u16::try_from(code).ok()?;
            let segments = u16_at(data, at + 6)? as usize / 2;
            let ends = at + 14;
            let starts = ends + 2 * segments + 2;
            let deltas = starts + 2 * segments;
            let offsets = deltas + 2 * segments;
            let segment = (0..segments)
                .find(|segment| u16_at(data, ends + 2 * segment).is_some_and(|end| end >= code))?;
            let start = u16_at(data, starts + 2 * segment)?;
            if start > code {
                return None;
            }
            let delta = u16_at(data, deltas + 2 * segment)?;
            let place = offsets + 2 * segment;
            match u16_at(data, place)? {
                0 => code.wrapping_add(delta),
                offset => {
                    match u16_at(data, place + offset as usize + 2 * (code - start) as usize)? {
                        0 => 0,
                        glyph => glyph.wrapping_add(delta),
                    }
                }
            }
        };
        (glyph != 0).then_some(glyph)
    }

    /// How far the pen moves past `glyph`.
    pub fn advance(&self, glyph: u16) -> f32 {
        let at = (glyph as usize).min(self.metrics.max(1) - 1);
        u16_at(self.data, self.hmtx + 4 * at).map_or(0.0, f32::from) / self.units
    }

    /// `glyph`'s outline: closed contours, their curves cut into lines.
    pub fn outline(&self, glyph: u16) -> Vec<Vec<Point>> {
        let mut contours = Vec::new();
        self.read(glyph, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut contours);
        for point in contours.iter_mut().flatten() {
            *point = point.map(|value| value / self.units);
        }
        contours
    }

    /// Adds `glyph`'s contours, in font units, placed by `[a b c d e f]`.
    fn read(
        &self,
        glyph: u16,
        place: [f32; 6],
        depth: u32,
        contours: &mut Vec<Vec<Point>>,
    ) -> Option<()> {
        if glyph as usize >= self.glyphs || depth > 6 {
            return None;
        }
        let data = self.data;
        let entry = self.loca + 4 * glyph as usize;
        let (start, end) = (u32_at(data, entry)?, u32_at(data, entry + 4)?);
        if end <= start {
            return None;
        }
        let at = self.glyf + start as usize;
        let count = u16_at(data, at)? as i16;
        let mut at = at + 10;
        if count < 0 {
            // A composite: an accented letter is a letter and its accent.
            loop {
                let flags = u16_at(data, at)?;
                let part = u16_at(data, at + 2)?;
                at += 4;
                let (x, y) = if flags & 1 != 0 {
                    let xy = (i16_at(data, at)?, i16_at(data, at + 2)?);
                    at += 4;
                    (f32::from(xy.0), f32::from(xy.1))
                } else {
                    let xy = (*data.get(at)? as i8, *data.get(at + 1)? as i8);
                    at += 2;
                    (f32::from(xy.0), f32::from(xy.1))
                };
                let mut fixed = || {
                    let value = f32::from(i16_at(data, at)?) / 16384.0;
                    at += 2;
                    Some(value)
                };
                let [a, b, c, d] = if flags & 8 != 0 {
                    let scale = fixed()?;
                    [scale, 0.0, 0.0, scale]
                } else if flags & 0x40 != 0 {
                    [fixed()?, 0.0, 0.0, fixed()?]
                } else if flags & 0x80 != 0 {
                    [fixed()?, fixed()?, fixed()?, fixed()?]
                } else {
                    [1.0, 0.0, 0.0, 1.0]
                };
                let [pa, pb, pc, pd, pe, pf] = place;
                let inner = [
                    pa * a + pc * b,
                    pb * a + pd * b,
                    pa * c + pc * d,
                    pb * c + pd * d,
                    pa * x + pc * y + pe,
                    pb * x + pd * y + pf,
                ];
                self.read(part, inner, depth + 1, contours);
                if flags & 0x20 == 0 {
                    return Some(());
                }
            }
        }
        let count = count as usize;
        let ends: Vec<usize> = (0..count)
            .map(|index| u16_at(data, at + 2 * index).map(usize::from))
            .collect::<Option<_>>()?;
        let points = ends.last()? + 1;
        at += 2 * count;
        at += 2 + u16_at(data, at)? as usize;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let flag = *data.get(at)?;
            at += 1;
            flags.push(flag);
            if flag & 8 != 0 {
                let times = *data.get(at)?;
                at += 1;
                flags.extend((0..times).map(|_| flag));
            }
        }
        let mut axis = |short: u8, same: u8| -> Option<Vec<f32>> {
            let mut value = 0i32;
            flags[..points]
                .iter()
                .map(|flag| {
                    if flag & short != 0 {
                        let step = i32::from(*data.get(at)?);
                        at += 1;
                        value += if flag & same != 0 { step } else { -step };
                    } else if flag & same == 0 {
                        value += i32::from(i16_at(data, at)?);
                        at += 2;
                    }
                    Some(value as f32)
                })
                .collect()
        };
        let xs = axis(2, 16)?;
        let ys = axis(4, 32)?;
        let [a, b, c, d, e, f] = place;
        let mut first = 0;
        for end in ends {
            let contour: Vec<(Point, bool)> = (first..=end)
                .map(|index| {
                    let (x, y) = (xs[index], ys[index]);
                    (
                        [a * x + c * y + e, b * x + d * y + f],
                        flags[index] & 1 != 0,
                    )
                })
                .collect();
            first = end + 1;
            contours.push(flatten(&contour));
        }
        Some(())
    }
}

/// A contour's points, on the curve or not, as a closed line.
fn flatten(contour: &[(Point, bool)]) -> Vec<Point> {
    let count = contour.len();
    let middle = |a: Point, b: Point| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    // Starts on the curve: at a point of it, or halfway between two that
    // are not.
    let Some(start) = (0..count).find(|index| contour[*index].1).or(Some(0)) else {
        return Vec::new();
    };
    if count < 2 {
        return Vec::new();
    }
    let mut from = if contour[start].1 {
        contour[start].0
    } else {
        middle(contour[count - 1].0, contour[start].0)
    };
    let opening = from;
    let mut line = vec![from];
    let mut pull: Option<Point> = None;
    let begin = usize::from(contour[start].1);
    let mut curve = |from: &mut Point, pull: Point, to: Point| {
        const STEPS: usize = 12;
        for step in 1..=STEPS {
            let t = step as f32 / STEPS as f32;
            let s = 1.0 - t;
            line.push([0, 1].map(|axis| {
                s * s * from[axis] + 2.0 * s * t * pull[axis] + t * t * to[axis]
            }));
        }
        *from = to;
    };
    for index in begin..count + begin {
        let (point, on) = if index == count + begin - 1 && begin == 1 {
            (opening, true)
        } else {
            contour[(start + index) % count]
        };
        match (pull, on) {
            (None, true) => {
                let by = middle(from, point);
                curve(&mut from, by, point);
            }
            (None, false) => pull = Some(point),
            (Some(by), true) => {
                curve(&mut from, by, point);
                pull = None;
            }
            (Some(by), false) => {
                curve(&mut from, by, middle(by, point));
                pull = Some(point);
            }
        }
    }
    if let Some(by) = pull {
        curve(&mut from, by, opening);
    }
    line
}

/// One letter's distance field and shape.
pub struct Letter {
    /// The field's corner nearest the origin, in ems (its left, its bottom).
    pub min: Point,
    /// The field's size in texels, and the distances, the bottom row first:
    /// ems to the outline, negative inside.
    pub size: [usize; 2],
    pub field: Vec<f32>,
    pub advance: f32,
    /// The ink's left and right at each of `PROFILE_ROWS` heights; none
    /// where the letter has no ink.
    profile: Vec<Option<(f32, f32)>>,
}

const PROFILE_ROWS: usize = 48;
/// The heights the profiles cover, in ems: descenders to accents.
const PROFILE_FROM: f32 = -0.25;
const PROFILE_TO: f32 = 1.0;

impl Letter {
    pub fn new(font: &Font, glyph: u16) -> Self {
        let contours = font.outline(glyph);
        let points = contours.iter().flatten();
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        for point in points {
            for axis in 0..2 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        let advance = font.advance(glyph);
        if min[0] > max[0] {
            return Self {
                min: [0.0, 0.0],
                size: [0, 0],
                field: Vec::new(),
                advance,
                profile: vec![None; PROFILE_ROWS],
            };
        }
        let min = min.map(|value| value - ROOM);
        let size = [0, 1].map(|axis| ((max[axis] + ROOM - min[axis]) * TEXELS).ceil() as usize + 1);
        let segments: Vec<(Point, Point)> = contours
            .iter()
            .flat_map(|contour| {
                (0..contour.len()).map(|index| (contour[index], contour[(index + 1) % contour.len()]))
            })
            .filter(|(a, b)| a != b)
            .collect();
        let field = (0..size[1])
            .flat_map(|row| (0..size[0]).map(move |column| (column, row)))
            .map(|(column, row)| {
                distance(
                    [
                        min[0] + (column as f32 + 0.5) / TEXELS,
                        min[1] + (row as f32 + 0.5) / TEXELS,
                    ],
                    &segments,
                )
            })
            .collect();
        let profile = (0..PROFILE_ROWS)
            .map(|row| {
                let y = PROFILE_FROM
                    + (PROFILE_TO - PROFILE_FROM) * (row as f32 + 0.5) / PROFILE_ROWS as f32;
                segments
                    .iter()
                    .filter(|(a, b)| (a[1] <= y) != (b[1] <= y))
                    .map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
                    .fold(None, |ink: Option<(f32, f32)>, x| {
                        Some(ink.map_or((x, x), |(left, right)| (left.min(x), right.max(x))))
                    })
            })
            .collect();
        Self {
            min,
            size,
            field,
            advance,
            profile,
        }
    }

    /// The ink's right edge and left edge at their furthest, from the pen.
    pub fn ink(&self) -> (f32, f32) {
        self.profile
            .iter()
            .flatten()
            .fold((f32::MAX, f32::MIN), |(left, right), (l, r)| {
                (left.min(*l), right.max(*r))
            })
    }
}

/// Ems from `point` to the nearest of `segments`, negative inside (by the
/// winding number).
fn distance(point: Point, segments: &[(Point, Point)]) -> f32 {
    let mut nearest = f32::MAX;
    let mut winding = 0;
    for (a, b) in segments {
        let (bx, by) = (b[0] - a[0], b[1] - a[1]);
        let (px, py) = (point[0] - a[0], point[1] - a[1]);
        let along = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
        let (dx, dy) = (px - bx * along, py - by * along);
        nearest = nearest.min(dx * dx + dy * dy);
        let side = bx * py - by * px;
        if a[1] <= point[1] {
            if b[1] > point[1] && side > 0.0 {
                winding += 1;
            }
        } else if b[1] <= point[1] && side < 0.0 {
            winding -= 1;
        }
    }
    let nearest = nearest.sqrt();
    if winding != 0 { -nearest } else { nearest }
}

/// The least room two letters side by side have at any height, as a font
/// spaces two straight stems; letters with more (`A` and `V`) move closer.
const STEM_ROOM: f32 = 0.11;
const CLOSEST: f32 = -0.13;

/// How far to move `right` toward `left` (negative is closer), from how
/// near their ink comes at any height.
pub fn kern(left: &Letter, right: &Letter) -> f32 {
    let mut room = f32::MAX;
    for (row, ink) in left.profile.iter().enumerate() {
        let Some((_, edge)) = ink else { continue };
        // A row above and below count too, so corners don't meet.
        for other in row.saturating_sub(2)..=(row + 2).min(PROFILE_ROWS - 1) {
            if let Some((start, _)) = right.profile[other] {
                room = room.min(left.advance - edge + start);
            }
        }
    }
    if room == f32::MAX {
        return 0.0;
    }
    (STEM_ROOM - room).clamp(CLOSEST, 0.0)
}

/// The letters a song needs, each made once, with how pairs of them kern.
pub struct Letters {
    font: Font,
    pub all: Vec<Letter>,
    places: HashMap<char, usize>,
    kerns: HashMap<(usize, usize), f32>,
}

impl Letters {
    /// Every character of `text` that `font` has, made on several threads.
    pub fn new(font: Font, text: impl Iterator<Item = char>) -> Self {
        let mut characters: Vec<char> = text.filter(|c| !c.is_whitespace()).collect();
        characters.sort_unstable();
        characters.dedup();
        let wanted: Vec<(char, u16)> = characters
            .into_iter()
            .filter_map(|character| Some((character, font.glyph(character)?)))
            .collect();
        let threads = 6;
        let mut all: Vec<Option<Letter>> = (0..wanted.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            let font = &font;
            let wanted = &wanted;
            let workers: Vec<_> = (0..threads)
                .map(|worker| {
                    scope.spawn(move || {
                        (worker..wanted.len())
                            .step_by(threads)
                            .map(|index| (index, Letter::new(font, wanted[index].1)))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for worker in workers {
                for (index, letter) in worker.join().expect("a letter") {
                    all[index] = Some(letter);
                }
            }
        });
        Self {
            places: wanted
                .iter()
                .enumerate()
                .map(|(index, (character, _))| (*character, index))
                .collect(),
            all: all.into_iter().flatten().collect(),
            kerns: HashMap::new(),
            font,
        }
    }

    /// `text` set on one line from 0: each letter, where its origin goes,
    /// and the width of the ink. `tracking` is added between letters.
    /// Characters the font lacks are left out.
    pub fn set(&mut self, text: &str, tracking: f32) -> (Vec<(usize, f32)>, f32) {
        let mut pen = 0.0;
        let mut before: Option<usize> = None;
        let mut line = Vec::new();
        for character in text.chars() {
            let Some(at) = self.places.get(&character).copied() else {
                if character.is_whitespace() {
                    pen += self.space();
                    before = None;
                }
                continue;
            };
            if let Some(before) = before {
                pen += tracking
                    + *self
                        .kerns
                        .entry((before, at))
                        .or_insert_with(|| kern(&self.all[before], &self.all[at]));
            }
            line.push((at, pen));
            pen += self.all[at].advance;
            before = Some(at);
        }
        // From the first letter's ink to the last's.
        let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else {
            return (line, 0.0);
        };
        let left = first.1 + self.all[first.0].ink().0;
        let right = last.1 + self.all[last.0].ink().1;
        for (_, x) in &mut line {
            *x -= left;
        }
        (line, right - left)
    }

    /// The width of a space.
    pub fn space(&self) -> f32 {
        self.font
            .glyph(' ')
            .map_or(0.25, |glyph| self.font.advance(glyph))
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    Some(u16_at(data, at)? as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Font {
        Font::parse(super::super::BOLD).expect("the app's font")
    }

    fn at(letter: &Letter, x: f32, y: f32) -> f32 {
        let column = ((x - letter.min[0]) * TEXELS - 0.5).round() as usize;
        let row = ((y - letter.min[1]) * TEXELS - 0.5).round() as usize;
        letter.field[row * letter.size[0] + column]
    }

    #[test]
    fn an_o_has_a_hole_and_an_i_is_a_bar() {
        let font = bold();
        let o = Letter::new(&font, font.glyph('O').expect("O"));
        let middle = o.advance / 2.0;
        assert!(at(&o, middle, 0.36) > 0.05, "the hole is outside");
        assert!(at(&o, 0.1, 0.36) < 0.0, "its stroke is inside");
        let i = Letter::new(&font, font.glyph('I').expect("I"));
        assert!(at(&i, i.advance / 2.0, 0.36) < -0.05);
        // A bar as tall as the capitals.
        assert!(at(&i, i.advance / 2.0, 0.70) < 0.0 && at(&i, i.advance / 2.0, 0.78) > 0.0);
    }

    #[test]
    fn an_accented_letter_is_read_whole() {
        let font = bold();
        let e = Letter::new(&font, font.glyph('E').expect("E"));
        let accented = Letter::new(&font, font.glyph('É').expect("É"));
        assert!(accented.size[1] > e.size[1] + 20, "the accent is on top");
        assert!((accented.advance - e.advance).abs() < 0.01);
    }

    #[test]
    fn letters_that_lean_apart_are_set_closer() {
        let mut letters = Letters::new(bold(), "AVHLT".chars());
        let (_, straight) = letters.set("HH", 0.0);
        let h = letters.set("H", 0.0).1;
        assert!((straight - 2.0 * h) < 0.2, "two stems keep the font's spacing");
        let gap = |letters: &mut Letters, pair: &str| {
            let (line, _) = letters.set(pair, 0.0);
            line[1].1 - line[0].1 - letters.all[line[0].0].advance
        };
        assert_eq!(gap(&mut letters, "HH"), 0.0);
        assert!(gap(&mut letters, "AV") < -0.05);
        assert!(gap(&mut letters, "LT") < -0.05);
    }

    #[test]
    fn characters_the_font_lacks_are_left_out() {
        let mut letters = Letters::new(bold(), "a漢b".chars());
        assert_eq!(letters.all.len(), 2);
        assert_eq!(letters.set("a漢b", 0.0).0.len(), 2);
    }
}
