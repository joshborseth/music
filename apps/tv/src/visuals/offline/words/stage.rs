//! What the words do: a song's timed words dealt into cards, each card laid
//! out, and where every letter is at any moment. Worked out from the time
//! alone, so any frame of a film can be drawn on its own.
//!
//! Three styles, picked by how hard each section of the song goes (or by
//! whoever directs the film, `Direction`):
//!
//! - **Slam**: a few words at a time, set like a poster, as wide as the
//!   screen, solid letters. Each word comes from the camera's side and hits
//!   its place on the moment it is sung; the others jolt, the camera shakes.
//!   The next card knocks the last one away.
//! - **Groove**: a line at a time, each word flipping up as it is sung.
//! - **Drift**: a line at a time, its letters coming out of a blur and
//!   floating off.
//!
//! A word comes as it is sung where its time was heard. Where only the
//! line's was, a word a little off looks wrong, and a phrase a little early
//! doesn't: a card's words come together, one right after the other, on the
//! beat where the phrase starts (`gather`).
//!
//! The words' plane is the world's: the screen is 2 units high around the
//! origin, `z` comes toward the camera, which stands at `DISTANCE`.

use std::f32::consts::TAU;
use std::ops::Range;

use super::font::Letters;
use super::timing::{Line, Word};
use crate::catalog::Analysis;

/// How far the camera stands from the words' plane.
pub const DISTANCE: f32 = 3.2;
/// A capital letter's height, in ems (Inter Display).
const CAPITAL: f32 = 0.727;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Slam,
    Groove,
    Drift,
}

impl Style {
    /// A section's style, from how hard it goes (`heat`).
    fn of(heat: f32) -> Self {
        if heat >= 0.56 {
            Self::Slam
        } else if heat >= 0.36 {
            Self::Groove
        } else {
            Self::Drift
        }
    }

    /// Seconds before a word is sung that it starts to come.
    fn lead(self) -> f64 {
        match self {
            Self::Slam => 0.10,
            Self::Groove => 0.07,
            Self::Drift => 0.25,
        }
    }

    /// Seconds from one word to the next where a phrase comes at once.
    fn ripple(self) -> f64 {
        match self {
            Self::Slam => 0.045,
            Self::Groove => 0.055,
            Self::Drift => 0.11,
        }
    }

    /// Seconds a card takes to go.
    fn exit(self) -> f64 {
        match self {
            Self::Slam => 0.26,
            Self::Groove => 0.30,
            Self::Drift => 0.90,
        }
    }

    /// Seconds a card stays after its last word, when nothing follows.
    fn linger(self) -> f64 {
        match self {
            Self::Slam => 0.8,
            Self::Groove => 1.2,
            Self::Drift => 1.8,
        }
    }

    /// How much of the scene's light the words take, at most, and the share
    /// of it they take from the whole scene, not only around them.
    fn dim(self) -> [f32; 2] {
        match self {
            Self::Slam => [0.66, 0.80],
            Self::Groove => [0.64, 0.50],
            Self::Drift => [0.64, 0.42],
        }
    }
}

/// What whoever directs the film wants of its words.
#[derive(Debug, Clone, Default)]
pub struct Direction {
    /// One style for the whole song, instead of each section's own.
    pub style: Option<Style>,
    /// Words to make the most of, in lower case.
    pub key_words: Vec<String>,
}

/// A letter's color, from the cover's (`look.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// The cover's own white.
    Hot,
    /// Its first color, and its second.
    Accent,
    Second,
    Deep,
}

/// One letter to draw.
#[derive(Debug, Clone, Copy)]
pub struct Drawn {
    /// Which of the song's letters it is, the same from one moment to the
    /// next.
    pub id: u32,
    pub letter: usize,
    /// From the letter's plane (ems, its origin on the baseline) to the world.
    pub place: Place,
    /// How deep the solid is, in ems; 0 is a flat letter.
    pub depth: f32,
    pub face: Ink,
    pub side: Ink,
    pub alpha: f32,
    /// How bright its colors are.
    pub light: f32,
    /// How soft its edge is, in ems.
    pub blur: f32,
    /// Only a line this wide along its edge, in ems; 0 fills it.
    pub outline: f32,
    /// How far it is lit up by its own impact, 0 to 1.
    pub flash: f32,
}

/// A word hitting its place.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub at: f64,
    pub power: f32,
    /// Where, in the world.
    pub center: [f32; 2],
}

/// What the words do to the rest of the picture at one moment.
#[derive(Debug, Clone, Copy, Default)]
pub struct Effect {
    /// How much of the scene's light the words take beside them, 0 to 1,
    /// and the share of that they take from all of it.
    pub dim: f32,
    pub wide: f32,
    /// How far the scene is pushed in.
    pub punch: f32,
    /// The camera's shake: across, up, and turned.
    pub shake: [f32; 3],
    /// Shock rings: where they started (world), how wide, how strong.
    pub rings: [[f32; 4]; 4],
}

struct Card {
    style: Style,
    words: Vec<Placed>,
    start: f64,
    /// When it starts to go.
    out: f64,
    seed: u32,
    heat: f32,
    /// An ad-lib, thrown in over the card that stays.
    aside: bool,
    /// Its words come one by one as they are sung, not all at once.
    heard: bool,
    center: [f32; 2],
}

/// A word in its card.
struct Placed {
    letters: Vec<(usize, f32)>,
    /// Its left end on the baseline, in the card, its width, and its size.
    at: [f32; 2],
    width: f32,
    em: f32,
    row: usize,
    start: f64,
    end: f64,
    power: f32,
    seed: u32,
    /// The same word came just before it.
    again: bool,
}

impl Placed {
    fn center(&self) -> [f32; 2] {
        [
            self.at[0] + self.width * self.em / 2.0,
            self.at[1] + CAPITAL * self.em / 2.0,
        ]
    }
}

pub struct Stage {
    cards: Vec<Card>,
    hits: Vec<Hit>,
}

/// The card's size for posters: the screen is 3.56 × 2 units, the song's
/// title and the clock keep the top.
const POSTER: [f32; 2] = [2.76, 1.22];
const TALLEST_ROW: f32 = 0.86;

impl Stage {
    pub fn new(
        lines: &[Line],
        analysis: &Analysis,
        direction: &Direction,
        letters: &mut Letters,
    ) -> Self {
        let mut cards: Vec<Card> = Vec::new();
        let mut last_words: Vec<String> = Vec::new();
        for line in lines {
            let heat = heat(analysis, line.words[0].start);
            let style = direction.style.unwrap_or_else(|| Style::of(heat));
            let mut before = f64::MIN;
            for dealt in deal(&line.words, line.until, style, line.heard) {
                let opens = dealt.start == 0;
                let mut words = line.words[dealt].to_vec();
                let last = words.last().map_or(line.until, |word| word.end);
                if !line.heard {
                    gather(&mut words, opens, before, style, analysis);
                }
                before = words[0].start;
                let words = &words[..];
                let aside = words.iter().all(|word| word.aside);
                let seed = seed_of(words);
                let shown: Vec<String> = words.iter().map(|word| write(&word.text, style)).collect();
                let powers: Vec<f32> = words
                    .iter()
                    .map(|word| power(word, analysis, direction))
                    .collect();
                let mut placed = lay_out(&shown, words, &powers, style, aside, letters);
                for word in &mut placed {
                    word.seed = hash(seed ^ (word.start * 64.0) as u32);
                }
                for (index, word) in shown.iter().enumerate() {
                    let before = index
                        .checked_sub(1)
                        .map(|before| &shown[before])
                        .or(last_words.last());
                    if let Some(placed) = placed.get_mut(index) {
                        placed.again = before == Some(word) || last_words == shown;
                    }
                }
                last_words = shown;
                cards.push(Card {
                    style,
                    heard: line.heard,
                    start: words[0].start,
                    out: last + style.linger(),
                    seed,
                    heat,
                    aside,
                    center: center(style, aside, seed, &placed),
                    words: placed,
                });
            }
        }
        // A card goes as the next one comes; an ad-lib only pushes out
        // another ad-lib.
        for index in 0..cards.len() {
            let aside = cards[index].aside;
            let next = cards[index + 1..]
                .iter()
                .find(|next| aside || !next.aside)
                .map(|next| next.start - next.style.lead() * 0.8);
            let card = &mut cards[index];
            let sung = card.words.last().map_or(card.start, |word| word.start) + 0.08;
            if let Some(next) = next {
                card.out = card.out.min(next).max(sung);
            }
        }
        let hits = cards
            .iter()
            .filter(|card| card.style != Style::Drift)
            .flat_map(|card| {
                // A phrase that comes at once hits once.
                let hits = if card.heard { card.words.len() } else { 1 };
                card.words.iter().take(hits).map(|word| Hit {
                    at: word.start,
                    power: word.power
                        * match card.style {
                            Style::Slam => 0.6 + 0.5 * card.heat,
                            _ => 0.22,
                        }
                        * if card.heard { 1.0 } else { 1.2 }
                        * if card.aside { 0.5 } else { 1.0 },
                    center: if !card.heard {
                        card.center
                    } else {
                        let [x, y] = word.center();
                        [card.center[0] + x, card.center[1] + y]
                    },
                })
            })
            .collect();
        Self { cards, hits }
    }

    /// Whether anything of the words shows at `t`.
    pub fn shows(&self, t: f64) -> bool {
        self.cards
            .iter()
            .any(|card| t > card.start - 0.4 && t < card.out + card.style.exit() + 0.4)
    }

    /// What the words do to the scene and the camera at `t`.
    pub fn effect(&self, t: f64) -> Effect {
        let mut effect = Effect::default();
        let mut all = 0.0f32;
        for card in &self.cards {
            let come = ramp(t, card.start - 0.18, card.start + 0.02);
            let gone = ramp(t, card.out + 0.1, card.out + card.style.exit() + 0.35);
            let weight = if card.aside { 0.6 } else { 1.0 };
            let [dim, wide] = card.style.dim();
            let dim = dim * weight * come * (1.0 - gone);
            // The whole scene by the most any card asks, so one card
            // following another in a new style doesn't jump.
            all = all.max(dim * wide);
            effect.dim = effect.dim.max(dim);
        }
        effect.wide = all / effect.dim.max(1e-3);
        let recent = self
            .hits
            .iter()
            .filter(|hit| (0.0..0.6).contains(&(t - hit.at)));
        let mut ring = 0;
        for hit in recent {
            let s = (t - hit.at) as f32;
            let shake = 0.020 * hit.power * hit.power * (-s / 0.07).exp();
            let turn = hit.power * 7.0;
            effect.shake[0] += shake * (s * 92.0 + turn).sin();
            effect.shake[1] += shake * (s * 79.0 + turn * 1.7).cos();
            effect.shake[2] += 0.35 * shake * (s * 64.0 + turn).sin();
            effect.punch += 0.045 * hit.power * hit.power * (-s / 0.09).exp();
            if hit.power > 0.85 && ring < effect.rings.len() {
                effect.rings[ring] = [
                    hit.center[0],
                    hit.center[1],
                    0.15 + 3.6 * s,
                    hit.power * (1.0 - s / 0.6).powi(2),
                ];
                ring += 1;
            }
        }
        effect.punch = effect.punch.min(0.09);
        effect
    }

    /// Every letter at `t`, in no order, as the camera (shaken) sees it.
    /// `kick` is the kick's pulse, 0 to 1.
    pub fn letters(&self, t: f64, kick: f32, letters: &Letters) -> Vec<Drawn> {
        let effect = self.effect(t);
        let [x, y, turn] = effect.shake;
        let camera = Place::at([x, y, 0.0]).turned([0.0, 0.0, turn]);
        let mut drawn: Vec<Drawn> = Vec::new();
        for (index, card) in self.cards.iter().enumerate() {
            let from = drawn.len();
            if t < card.start - card.style.lead() || t > card.out + card.style.exit() {
                continue;
            }
            match card.style {
                Style::Slam => slam(card, t, kick, &camera, letters, &mut drawn),
                Style::Groove => groove(card, t, kick, &camera, &mut drawn),
                Style::Drift => drift(card, t, &camera, &mut drawn),
            }
            for letter in &mut drawn[from..] {
                letter.id |= (index as u32) << 14;
            }
        }
        drawn.retain(|letter| letter.alpha > 0.004 && letter.place.to[2] < DISTANCE - 0.25);
        drawn
    }
}

/// How hard the song goes at `t`: its drive, and how loud this section is.
fn heat(analysis: &Analysis, t: f64) -> f32 {
    let section = analysis
        .sections
        .iter()
        .rev()
        .find(|section| section.start_seconds <= t + 0.25);
    let energy = section.map_or(0.7, |section| section.energy);
    let climax = analysis
        .choreography
        .climax
        .as_ref()
        .is_some_and(|climax| (climax.start_seconds - 0.25..climax.end_seconds).contains(&t));
    analysis.drive * (0.4 + 0.6 * energy) + if climax { 0.08 } else { 0.0 }
}

/// How hard a word hits: harder on the bar, on a landing, and for a word
/// held long or named by the direction.
fn power(word: &Word, analysis: &Analysis, direction: &Direction) -> f32 {
    let near = |times: &[f64], reach: f64| {
        let at = times.partition_point(|time| *time < word.start - reach);
        times
            .get(at)
            .is_some_and(|time| (time - word.start).abs() <= reach)
    };
    let landing = analysis
        .choreography
        .builds
        .iter()
        .any(|build| (build.land_seconds - word.start).abs() < 0.12);
    let plain: String = word
        .text
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .collect();
    let mut power = 0.62f32;
    if near(&analysis.downbeats, 0.07) {
        power += 0.22;
    } else if near(&analysis.beats, 0.05) {
        power += 0.10;
    }
    if near(&analysis.snares, 0.04) || near(&analysis.kicks, 0.04) {
        power += 0.08;
    }
    if landing {
        power += 0.35;
    }
    if word.end - word.start > 0.5 {
        power += 0.12;
    }
    if direction.key_words.contains(&plain) {
        power += 0.35;
    }
    if word.text.ends_with('!') {
        power += 0.1;
    }
    // The words that only hold a line together don't hit.
    if matches!(
        plain.as_str(),
        "a" | "an" | "the" | "to" | "of" | "and" | "in" | "on" | "if" | "or" | "as" | "at" | "it"
    ) {
        power -= 0.22;
    }
    power.clamp(0.3, 1.3)
}

/// A word as it is shown.
fn write(text: &str, style: Style) -> String {
    let text = text.replace(['’', '‘'], "'");
    match style {
        Style::Slam => text
            .trim_end_matches([',', '.', ';', ':', '-', '–', '—'])
            .to_uppercase(),
        Style::Groove => text.trim_end_matches([',', '.', ';', ':']).to_owned(),
        Style::Drift => text,
    }
}

/// A word said on the way to the next one.
fn leads_on(word: &Word) -> bool {
    matches!(
        word.text.to_lowercase().as_str(),
        "a" | "an" | "the" | "to" | "of" | "and" | "in" | "on" | "if" | "or" | "as" | "at" | "for"
            | "from" | "with" | "but" | "so" | "i" | "i'm" | "i'll" | "you're" | "my" | "your"
            | "his" | "her" | "our" | "their" | "we" | "they" | "he" | "she" | "when" | "that"
    )
}

/// Brings a card's words in together, where each one's time is a guess: on
/// the beat, or the one between two, where the phrase should start, and
/// rather before it than after. The line's first words have the line's own
/// time (`opens`); `before` is when its last card came.
fn gather(words: &mut [Word], opens: bool, before: f64, style: Style, analysis: &Analysis) {
    let guess = words[0].start;
    let start = if opens {
        guess
    } else {
        let wanted = guess - 0.08;
        let at = analysis.beats.partition_point(|beat| *beat < wanted - 1.0);
        let beats = &analysis.beats[at..];
        beats
            .windows(2)
            .take_while(|pair| pair[0] < wanted + 1.0)
            .flat_map(|pair| [pair[0], (pair[0] + pair[1]) / 2.0])
            .filter(|beat| (wanted - 0.16..wanted + 0.12).contains(beat))
            .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
            .unwrap_or(wanted)
            .max(before + 0.3)
    };
    for (index, word) in words.iter_mut().enumerate() {
        word.start = start + style.ripple() * index as f64;
        word.end = word.start + 0.25;
    }
}

/// Deals a line's words into cards. Guessed times make fewer, longer ones.
fn deal(words: &[Word], until: f64, style: Style, heard: bool) -> Vec<Range<usize>> {
    let mut dealt: Vec<Range<usize>> = Vec::new();
    let count = |range: &Range<usize>| -> usize {
        words[range.clone()]
            .iter()
            .map(|word| word.text.chars().count())
            .sum()
    };
    let mut from = 0;
    for next in 1..words.len() {
        let held = from..next;
        let life = words[next].start - words[from].start;
        let size = count(&held);
        let pause = words[next].start - words[next - 1].end;
        let stop = words[next - 1].text.ends_with([',', '.', '!', '?', ';', ':']);
        let turns = words[next].aside != words[next - 1].aside;
        let more = size + words[next].text.chars().count();
        let breaks = turns
            || match style {
                Style::Slam if !heard => {
                    more > 24
                        || held.len() >= 6
                        || (stop && life >= 0.5)
                        || (pause > 0.3 && life >= 0.5)
                        || (life >= 0.9 && size >= 8)
                }
                Style::Slam => {
                    more > 17
                        || held.len() >= 5
                        || life >= 0.95
                        || (stop && life >= 0.34)
                        || (pause > 0.3 && life >= 0.3)
                        || (life >= 0.52 && size >= 6)
                }
                // Two rows at most.
                Style::Groove => more > 34 || (pause > 0.8 && size > 8),
                Style::Drift => more > 64 || (pause > 1.5 && size > 12),
            };
        if breaks {
            dealt.push(held);
            from = next;
        }
    }
    dealt.push(from..words.len());
    // A phrase doesn't end on a word that leads into the next.
    if !heard {
        for index in 1..dealt.len() {
            while dealt[index - 1].len() > 1
                && leads_on(&words[dealt[index - 1].end - 1])
                && dealt[index].len() < 7
                && count(&(dealt[index].start - 1..dealt[index].end)) <= 26
            {
                dealt[index - 1].end -= 1;
                dealt[index].start -= 1;
            }
        }
    }
    // A card too short to read joins the one before, if it fits there.
    if style == Style::Slam {
        let mut index = dealt.len();
        while index > 1 {
            index -= 1;
            let end = dealt
                .get(index + 1)
                .map_or(until, |next| words[next.start].start);
            let short = end - words[dealt[index].start].start < 0.30;
            let joined = dealt[index - 1].start..dealt[index].end;
            let alike = words[joined.start].aside == words[joined.end - 1].aside;
            if short && alike && count(&joined) <= 26 && joined.len() <= 7 {
                dealt[index - 1] = joined;
                dealt.remove(index);
            }
        }
    }
    dealt
}

/// Sets a card's words: their rows, sizes, and places around its middle.
fn lay_out(
    shown: &[String],
    words: &[Word],
    powers: &[f32],
    style: Style,
    aside: bool,
    letters: &mut Letters,
) -> Vec<Placed> {
    let tracking = match style {
        Style::Slam => -0.012,
        Style::Groove => -0.005,
        Style::Drift => 0.004,
    };
    let set: Vec<(Vec<(usize, f32)>, f32)> = shown
        .iter()
        .map(|word| letters.set(word, tracking))
        .collect();
    let space = match style {
        Style::Slam => 0.28,
        // Words are measured by their ink: a space, and the room letters
        // keep on both sides.
        _ => letters.space() + 0.11,
    };
    let width = |row: &Range<usize>| -> f32 {
        set[row.clone()].iter().map(|(_, width)| width).sum::<f32>()
            + space * (row.len().max(1) - 1) as f32
    };
    // Each row's size, for the rows that fill the card best.
    let (rows, sizes, gap): (Vec<Range<usize>>, Vec<f32>, f32) = match style {
        Style::Slam => {
            let [wide, tall] = if aside { [1.35, 0.5] } else { POSTER };
            let gap = 0.075;
            let mut best: Option<(f32, Vec<Range<usize>>, Vec<f32>)> = None;
            for cuts in 0u32..1 << (shown.len().min(7) - 1) {
                let rows = cut(shown.len(), cuts);
                let mut sizes: Vec<f32> = rows
                    .iter()
                    .map(|row| (wide / width(row).max(0.05)).min(TALLEST_ROW / CAPITAL))
                    .collect();
                let height = sizes.iter().map(|em| em * CAPITAL).sum::<f32>()
                    + gap * (rows.len() - 1) as f32;
                let fit = (tall / height).min(1.0);
                for size in &mut sizes {
                    *size *= fit;
                }
                let filled: f32 = rows
                    .iter()
                    .zip(&sizes)
                    .map(|(row, em)| width(row) * em * em * CAPITAL)
                    .sum();
                // Rows near each other in size read as one thought.
                let (small, large) = sizes.iter().fold((f32::MAX, 0.0f32), |(s, l), em| {
                    (s.min(*em), l.max(*em))
                });
                let score = filled * (0.6 + 0.4 * small / large);
                if best.as_ref().is_none_or(|(most, ..)| score > *most) {
                    best = Some((score, rows, sizes));
                }
            }
            let (_, rows, sizes) = best.unwrap_or_default();
            (rows, sizes, gap)
        }
        Style::Groove | Style::Drift => {
            let (widest, most) = match style {
                Style::Groove => (2.70, if aside { 0.19 } else { 0.40 }),
                _ => (2.60, if aside { 0.15 } else { 0.26 }),
            };
            let whole = width(&(0..shown.len()));
            let least = if style == Style::Groove { 0.28 } else { 0.21 };
            let count = ((whole * least / widest).ceil() as usize).clamp(1, 3);
            let rows = balance(shown.len(), count, &width);
            let longest = rows.iter().map(&width).fold(0.05, f32::max);
            let em = (widest / longest).min(most);
            let sizes = vec![em; rows.len()];
            (rows, sizes, em * 0.48)
        }
    };
    let height =
        sizes.iter().map(|em| em * CAPITAL).sum::<f32>() + gap * (rows.len().max(1) - 1) as f32;
    let mut top = height / 2.0;
    let mut placed = Vec::new();
    for (index, (row, em)) in rows.iter().zip(&sizes).enumerate() {
        let mut x = -width(row) * em / 2.0;
        let y = top - CAPITAL * em;
        for word in row.clone() {
            let (letters, wide) = &set[word];
            placed.push(Placed {
                letters: letters.clone(),
                at: [x, y],
                width: *wide,
                em: *em,
                row: index,
                start: words[word].start,
                end: words[word].end,
                power: powers[word],
                seed: 0,
                again: false,
            });
            x += (wide + space) * em;
        }
        top = y - gap;
    }
    placed
}

/// `count` words in rows, cut after each word whose bit is set.
fn cut(count: usize, cuts: u32) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut from = 0;
    for word in 0..count {
        if word + 1 == count || cuts >> word & 1 == 1 {
            rows.push(from..word + 1);
            from = word + 1;
        }
    }
    rows
}

/// `count` words in `rows` rows about as long as each other.
fn balance(
    count: usize,
    rows: usize,
    width: &impl Fn(&Range<usize>) -> f32,
) -> Vec<Range<usize>> {
    if rows <= 1 || count < 2 {
        return std::iter::once(0..count).collect();
    }
    let cuts = 1u32 << (count.min(16) - 1);
    (0..cuts)
        .filter(|cuts| cuts.count_ones() as usize == rows.min(count) - 1)
        .map(|cuts| cut(count, cuts))
        .min_by(|a, b| {
            let longest =
                |rows: &Vec<Range<usize>>| rows.iter().map(width).fold(0.0f32, f32::max);
            longest(a).total_cmp(&longest(b))
        })
        .unwrap_or_else(|| std::iter::once(0..count).collect())
}

/// Where a card's middle goes.
fn center(style: Style, aside: bool, seed: u32, placed: &[Placed]) -> [f32; 2] {
    let side = if seed & 1 == 0 { 1.0 } else { -1.0 };
    let half = placed
        .iter()
        .map(|word| (word.at[0] + word.width * word.em).abs())
        .fold(0.0, f32::max);
    // As far to the side as it fits.
    let aside_x = (1.55 - half).max(0.0);
    match (style, aside) {
        (Style::Slam, false) => [0.0, -0.06],
        (Style::Slam, true) => [side * aside_x.min(0.75), if seed & 2 == 0 { 0.48 } else { -0.60 }],
        (Style::Groove, false) => [side * aside_x * 0.55 * unit(seed, 3), -0.18],
        (Style::Groove, true) => [side * aside_x.min(0.8), 0.36],
        (Style::Drift, false) => [0.0, -0.16],
        (Style::Drift, true) => [0.0, -0.52],
    }
}

// THE MOVES

/// A letter of a card: its word, its place in it, and which copy it is.
fn id(word: usize, letter: usize, copy: u32) -> u32 {
    (word as u32 & 31) << 9 | (letter as u32 & 127) << 2 | copy
}

fn slam(
    card: &Card,
    t: f64,
    kick: f32,
    camera: &Place,
    letters: &Letters,
    drawn: &mut Vec<Drawn>,
) {
    let life = (t - card.start) as f32;
    let side = if card.seed & 4 == 0 { 1.0 } else { -1.0 };
    let lean = if card.seed & 8 == 0 { 1.0 } else { -1.0 };
    let calm = 1.0 - (-life.max(0.0) / 1.2).exp();
    // The whole card stands at an angle, so its letters show their depth,
    // and turns slowly while the camera pushes in.
    let angle = [
        lean * 0.10 * (1.0 - 0.5 * calm),
        side * (0.34 - 0.16 * calm),
        lean * side * if card.aside { 0.13 } else { 0.040 },
    ];
    let push = 0.97 + 0.05 * calm + 0.022 * kick * card.heat;
    let place = camera
        .then(&Place::at([card.center[0], card.center[1], 0.0]).turned(angle).scaled(push));
    let (face, side_ink) = if card.aside {
        (Ink::Accent, Ink::Deep)
    } else {
        match card.seed >> 4 & 3 {
            0 | 1 => (Ink::Hot, Ink::Accent),
            2 => (Ink::Accent, Ink::Deep),
            _ => (Ink::Hot, Ink::Second),
        }
    };
    let leaving = ((t - card.out) / card.style.exit()) as f32;
    let exit = card.seed >> 7 & 3;

    for (index, word) in card.words.iter().enumerate() {
        let lead = card.style.lead() as f32;
        let sung = (t - word.start) as f32;
        if sung < -lead {
            continue;
        }
        let [cx, cy] = word.center();
        // How it comes: from the camera's side, mostly.
        let come = (1.0 + sung / lead).clamp(0.0, 1.0);
        let left = 1.0 - come * come;
        let mut shift = [0.0, 0.0, 0.0];
        let mut turn = [0.0, 0.0, 0.0];
        let way = if unit(word.seed, 1) < 0.5 { -1.0 } else { 1.0 };
        match (word.power > 0.9, word.seed >> 3 & 7) {
            (false, 0 | 1) => {
                // A whip in from the side.
                shift[0] = way * 2.4 * left;
                turn[1] = way * 1.1 * left;
            }
            (false, 2) => {
                // Dropped from above.
                shift[1] = 1.7 * left;
                turn[0] = 0.9 * left;
            }
            _ => {
                shift[2] = 2.15 * left;
                turn[2] = way * 0.35 * left;
            }
        }
        // It hits, and rings like a struck plate.
        if sung > 0.0 {
            let ring = (-sung / 0.075).exp() * (TAU * sung / 0.17).sin();
            shift[2] -= 0.24 * word.power * ring;
            turn[0] += 0.10 * word.power * ring * lean;
        }
        // Later words' hits jolt it, away from them.
        for other in &card.words[index + 1..] {
            let since = (t - other.start) as f32;
            if (0.0..0.5).contains(&since) {
                let jolt = other.power * (-since / 0.08).exp() * (TAU * since / 0.19).sin();
                let [ox, oy] = other.center();
                shift[2] -= 0.13 * jolt;
                shift[0] += 0.05 * jolt * (cx - ox).signum();
                shift[1] += 0.05 * jolt * (cy - oy).signum();
                turn[2] += 0.025 * jolt * (cx - ox).signum();
            }
        }
        let alpha = smooth(0.0, 0.35, come);
        let flash = if sung >= 0.0 {
            0.75 * word.power.min(1.0) * (-sung / 0.05).exp()
        } else {
            0.0
        };
        let hinge = place
            .then(&Place::at([cx + shift[0], cy + shift[1], shift[2]]).turned(turn))
            .then(&Place::at([-cx, -cy, 0.0]));
        for (order, (letter, x)) in word.letters.iter().enumerate() {
            let lx = word.at[0] + x * word.em;
            let middle = lx + letters.all[*letter].advance * word.em / 2.0;
            let mut gone = 1.0;
            let mut light = 1.0;
            let mut own = Place::at([0.0; 3]);
            if leaving > 0.0 {
                let q = leaving.min(1.0);
                let pick = |n: u32| unit(hash(word.seed ^ (order as u32 + 1) * 0x9e37), n) - 0.5;
                let spin = |own: Place, turn: [f32; 3], shift: [f32; 3]| {
                    own.then(
                        &Place::at([middle + shift[0], cy + shift[1], shift[2]]).turned(turn),
                    )
                    .then(&Place::at([-middle, -cy, 0.0]))
                };
                match exit {
                    // Past the camera.
                    0 => {
                        let q = q * q;
                        own = spin(
                            own,
                            [pick(1) * q, pick(2) * q, pick(3) * 1.2 * q],
                            [middle * 0.9 * q, (cy + pick(4) * 0.5) * 0.9 * q, 2.9 * q],
                        );
                        gone = 1.0 - smooth(0.55, 1.0, q);
                    }
                    // Knocked to pieces.
                    1 => {
                        own = spin(
                            own,
                            [pick(1) * 7.0 * q, pick(2) * 7.0 * q, pick(3) * 5.0 * q],
                            [
                                (middle * 1.1 + pick(4) * 1.4) * q,
                                (cy * 1.2 + pick(5) * 1.2) * q - 1.3 * q * q,
                                pick(6) * 2.6 * q,
                            ],
                        );
                        gone = 1.0 - smooth(0.5, 1.0, q);
                    }
                    // Each row whipped off its own way.
                    2 => {
                        let row = if word.row.is_multiple_of(2) { 1.0 } else { -1.0 };
                        own = Place::at([row * side * 4.2 * q * q, 0.0, 0.0]);
                        gone = 1.0 - smooth(0.7, 1.0, q);
                    }
                    // Sunk into the dark, the next card in front of it.
                    _ => {
                        let fall = 1.0 - (1.0 - q) * (1.0 - q);
                        own = Place::at([0.0, 0.0, -3.4 * fall]);
                        light = 1.0 - 0.8 * fall;
                        gone = 1.0 - smooth(0.35, 1.0, q);
                    }
                }
            }
            let base = Drawn {
                id: id(index, order, 0),
                letter: *letter,
                place: hinge
                    .then(&own)
                    .then(&Place::at([lx, word.at[1], 0.0]).scaled(word.em)),
                depth: if card.aside { 0.12 } else { 0.20 },
                face,
                side: side_ink,
                alpha: alpha * gone,
                light,
                blur: 0.0,
                outline: 0.0,
                flash,
            };
            drawn.push(base);
            // A word said again, or hit hardest, leaves outlines of itself
            // behind, going back into the dark.
            if sung > 0.0 && (word.again || word.power > 1.05) && leaving <= 0.0 {
                let grow = 1.0 - (-sung / 0.16).exp();
                for copy in 1..=3 {
                    let back = copy as f32 * 0.42 * grow;
                    let spread = Place::at([0.0, 0.0, -back - 0.2 * word.em]);
                    drawn.push(Drawn {
                        id: id(index, order, copy),
                        place: hinge
                            .then(&spread)
                            .then(&Place::at([lx, word.at[1], 0.0]).scaled(word.em)),
                        depth: 0.0,
                        face: Ink::Accent,
                        alpha: alpha * gone * grow * 0.62 / copy as f32 * (-sung / 1.1).exp(),
                        outline: 0.020,
                        flash: 0.0,
                        ..base
                    });
                }
            }
        }
    }
}

fn groove(card: &Card, t: f64, kick: f32, camera: &Place, drawn: &mut Vec<Drawn>) {
    let life = (t - card.start) as f32;
    let calm = 1.0 - (-life.max(0.0) / 2.0).exp();
    let place = camera.then(
        &Place::at([card.center[0], card.center[1] + 0.014 * kick, 0.0])
            .turned([
                0.04,
                -0.16 * card.center[0] + 0.10 * (0.5 - calm) * sign(card.seed, 4),
                0.02 * sign(card.seed, 8),
            ])
            .scaled(0.98 + 0.05 * calm + 0.012 * kick),
    );
    let leaving = ((t - card.out) / card.style.exit()) as f32;
    for (index, word) in card.words.iter().enumerate() {
        let sung = (t - word.start) as f32;
        let come = ((sung + card.style.lead() as f32) / 0.20).clamp(0.0, 1.0);
        if come <= 0.0 {
            continue;
        }
        let [cx, _] = word.center();
        // It flips up past upright and settles.
        let settle = back(come);
        let until = card
            .words
            .get(index + 1)
            .map_or(word.end, |next| next.start);
        let held = smooth(-0.05, 0.05, sung) * (1.0 - ramp(t, until, until + 0.18));
        let hinge = place
            .then(
                &Place::at([cx, word.at[1], 0.13 * held + 0.05 * held * word.power]).turned([
                    -1.45 * (1.0 - settle),
                    0.0,
                    0.0,
                ]),
            )
            .then(&Place::at([-cx, -word.at[1], 0.0]));
        for (order, (letter, x)) in word.letters.iter().enumerate() {
            let mut shift = [0.0, 0.0, 0.0];
            let mut gone = 1.0;
            if leaving > 0.0 {
                let at = word.letters.len() * index + order;
                let q = (leaving * 1.6 - 0.6 * (at as f32 * 0.37).fract()).clamp(0.0, 1.0);
                shift = [0.0, 0.22 * q * q, -0.5 * q * q];
                gone = 1.0 - q;
            }
            drawn.push(Drawn {
                id: id(index, order, 0),
                letter: *letter,
                place: hinge
                    .then(&Place::at(shift))
                    .then(&Place::at([word.at[0] + x * word.em, word.at[1], 0.0]).scaled(word.em)),
                depth: 0.14,
                face: if held > 0.5 { Ink::Accent } else { Ink::Hot },
                side: Ink::Deep,
                alpha: smooth(0.0, 0.5, come) * gone,
                light: 0.95 + 0.20 * held,
                blur: 0.0,
                outline: 0.0,
                flash: 0.35 * held * (-sung.max(0.0) / 0.10).exp(),
            });
        }
    }
}

fn drift(card: &Card, t: f64, camera: &Place, drawn: &mut Vec<Drawn>) {
    let life = (t - card.start) as f32;
    let phase = unit(card.seed, 2) * TAU;
    let place = camera.then(
        &Place::at([
            0.03 * (life * 0.33 + phase).sin(),
            card.center[1] + 0.02 * (life * 0.5 + phase).cos(),
            -0.06 + 0.035 * life,
        ])
        .turned([0.03 * (life * 0.4).sin(), 0.07 * (life * 0.27 + phase).sin(), 0.0]),
    );
    let leaving = ((t - card.out) / card.style.exit()) as f32;
    for (index, word) in card.words.iter().enumerate() {
        let long = (word.end - word.start).clamp(0.25, 1.2) as f32;
        for (order, (letter, x)) in word.letters.iter().enumerate() {
            let turn = order as f32 / word.letters.len() as f32 * long * 0.7;
            let sung = (t - word.start) as f32 + card.style.lead() as f32 - turn;
            let come = smooth(0.0, 0.55, sung);
            if come <= 0.0 {
                continue;
            }
            let own = hash(word.seed ^ (order as u32 + 7) * 0x1f35);
            let mut q = 0.0;
            if leaving > 0.0 {
                q = smooth(0.0, 1.0, leaving * 1.4 - 0.4 * unit(own, 1));
            }
            // Each letter floats a little on its own.
            let float = [
                0.10 * (unit(own, 2) - 0.5) * q,
                -0.035 * (1.0 - come)
                    + 0.004 * (life * 1.1 + unit(own, 3) * TAU).sin()
                    + 0.10 * q * (0.4 + unit(own, 4)),
                0.15 * (1.0 - come) + 0.25 * q * (unit(own, 5) - 0.3),
            ];
            // Brightest as it is sung.
            let glow = (-((sung - 0.35) / 0.5).powi(2)).exp();
            drawn.push(Drawn {
                id: id(index, order, 0),
                letter: *letter,
                place: place.then(&Place::at(float)).then(
                    &Place::at([word.at[0] + x * word.em, word.at[1], 0.0]).scaled(word.em),
                ),
                depth: 0.0,
                face: Ink::Hot,
                side: Ink::Hot,
                alpha: come * (1.0 - q),
                light: 0.88 + 0.3 * glow,
                blur: 0.10 * (1.0 - come) + 0.11 * q,
                outline: 0.0,
                flash: 0.0,
            });
        }
    }
}

// THE SUMS

/// A turn, a scale, and a move: where something is, and how it stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its axes: where right, up, and toward the viewer point.
    pub axes: [[f32; 3]; 3],
    pub to: [f32; 3],
}

impl Place {
    pub fn at(to: [f32; 3]) -> Self {
        Self {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            to,
        }
    }

    /// Turned about its own right, up, and facing axes, in that order.
    pub fn turned(self, [x, y, z]: [f32; 3]) -> Self {
        let (sx, cx) = x.sin_cos();
        let (sy, cy) = y.sin_cos();
        let (sz, cz) = z.sin_cos();
        // Columns of Rz · Ry · Rx.
        let turn = Self {
            axes: [
                [cz * cy, sz * cy, -sy],
                [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx],
                [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx],
            ],
            to: [0.0; 3],
        };
        self.then(&turn)
    }

    pub fn scaled(self, by: f32) -> Self {
        Self {
            axes: self.axes.map(|axis| axis.map(|value| value * by)),
            ..self
        }
    }

    /// `inner`, as it stands in this place.
    pub fn then(&self, inner: &Self) -> Self {
        Self {
            axes: inner.axes.map(|axis| self.point_way(axis)),
            to: self.point(inner.to),
        }
    }

    fn point_way(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let [a, b, c] = self.axes;
        [0, 1, 2].map(|i| a[i] * x + b[i] * y + c[i] * z)
    }

    pub fn point(&self, point: [f32; 3]) -> [f32; 3] {
        let way = self.point_way(point);
        [0, 1, 2].map(|i| way[i] + self.to[i])
    }

    /// How much it is scaled.
    pub fn scale(&self) -> f32 {
        self.axes[0].iter().map(|value| value * value).sum::<f32>().sqrt()
    }

    /// Where the world's `point` is, as seen in this place (its axes at
    /// right angles and scaled alike, as every place here is).
    pub fn inside(&self, point: [f32; 3]) -> [f32; 3] {
        let scale = self.scale().max(1e-6);
        let off = [0, 1, 2].map(|i| point[i] - self.to[i]);
        self.axes.map(|axis| {
            axis.iter().zip(off).map(|(a, b)| a * b).sum::<f32>() / (scale * scale)
        })
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ramp(t: f64, from: f64, to: f64) -> f32 {
    smooth(0.0, 1.0, ((t - from) / (to - from)) as f32)
}

/// Eases out past 1 and back.
fn back(t: f32) -> f32 {
    let over = 1.9;
    let s = t - 1.0;
    1.0 + (over + 1.0) * s * s * s + over * s * s
}

fn sign(seed: u32, bit: u32) -> f32 {
    if seed & bit == 0 { 1.0 } else { -1.0 }
}

fn hash(value: u32) -> u32 {
    let mut x = value.wrapping_add(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x21f0_aaad);
    x = (x ^ (x >> 15)).wrapping_mul(0x735a_2d97);
    x ^ (x >> 15)
}

/// The `n`th number from 0 to 1 of `seed`.
fn unit(seed: u32, n: u32) -> f32 {
    (hash(seed.wrapping_add(n.wrapping_mul(0x0101_4d2b))) >> 8) as f32 / (1 << 24) as f32
}

/// The same words always move the same way, so a chorus comes back as it was.
fn seed_of(words: &[Word]) -> u32 {
    let mut seed = 0x811c_9dc5u32;
    for byte in words.iter().flat_map(|word| word.text.bytes().chain([b' '])) {
        seed = (seed ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0193);
    }
    hash(seed)
}

#[cfg(test)]
mod tests {
    use super::super::font::Font;
    use super::*;

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word {
            text: text.to_owned(),
            start,
            end,
            aside: false,
        }
    }

    fn analysis(drive: f32) -> Analysis {
        serde_json::from_value(serde_json::json!({
            "videoId": "test", "durationSeconds": 20.0, "tempo": 120.0,
            "beats": [], "downbeats": [], "drops": [], "accents": [],
            "sections": [{"startSeconds": 0.0, "endSeconds": 20.0, "kind": "Chorus",
                          "group": 1, "energy": 1.0}],
            "energyStepSeconds": 0.1, "energy": [], "drive": drive,
        }))
        .expect("an analysis")
    }

    fn line(text: &str, start: f64, each: f64) -> Line {
        let words: Vec<Word> = text
            .split(' ')
            .enumerate()
            .map(|(index, text)| {
                let at = start + each * index as f64;
                word(text, at, at + each)
            })
            .collect();
        let until = words.last().unwrap().end;
        Line {
            words,
            heard: true,
            until,
        }
    }

    fn stage(lines: &[Line], drive: f32) -> (Stage, Letters) {
        let font = Font::parse(super::super::BOLD).expect("the font");
        let text: String = lines
            .iter()
            .flat_map(|line| &line.words)
            .map(|word| word.text.clone() + &word.text.to_uppercase())
            .collect();
        let mut letters = Letters::new(font, text.chars());
        let stage = Stage::new(lines, &analysis(drive), &Direction::default(), &mut letters);
        (stage, letters)
    }

    /// Where a letter's origin shows on the screen, 1 at its edges.
    fn seen(place: &Place) -> [f32; 2] {
        let [x, y, z] = place.to;
        let near = DISTANCE / (DISTANCE - z);
        [x * near / (16.0 / 9.0), y * near]
    }

    #[test]
    fn a_hard_song_slams_and_a_soft_one_drifts() {
        assert_eq!(Style::of(heat(&analysis(0.9), 1.0)), Style::Slam);
        assert_eq!(Style::of(heat(&analysis(0.5), 1.0)), Style::Groove);
        assert_eq!(Style::of(heat(&analysis(0.2), 1.0)), Style::Drift);
    }

    #[test]
    fn every_word_is_dealt_once_in_order() {
        let line = line("if I give them everything and they don't love me", 1.0, 0.19);
        for style in [Style::Slam, Style::Groove, Style::Drift] {
            let dealt = deal(&line.words, line.until, style, true);
            let all: Vec<usize> = dealt.iter().cloned().flatten().collect();
            assert_eq!(all, (0..line.words.len()).collect::<Vec<_>>(), "{style:?}");
        }
        assert!(deal(&line.words, line.until, Style::Slam, true).len() >= 3);
        assert_eq!(deal(&line.words, line.until, Style::Drift, true).len(), 1);
    }

    #[test]
    fn a_word_is_in_its_place_when_it_is_sung() {
        let (stage, letters) = stage(&[line("living on the floors", 1.0, 0.3)], 0.9);
        let card = &stage.cards[0];
        let word = &card.words[0];
        // It comes from the camera's side or the edges, fast, and is there
        // on its moment.
        let before = stage.letters(word.start - 0.06, 0.0, &letters);
        let on = stage.letters(word.start, 0.0, &letters);
        let after = stage.letters(word.start + 0.001, 0.0, &letters);
        let moved = |a: &Drawn, b: &Drawn| {
            let (a, b) = (seen(&a.place), seen(&b.place));
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        assert!(moved(&before[0], &on[0]) > 0.05);
        assert!(moved(&on[0], &after[0]) < 0.02);
    }

    #[test]
    fn a_guessed_phrase_does_not_end_on_a_word_that_leads_on() {
        let line = line("Friends told me if I made money, I would die", 1.0, 0.24);
        let dealt = deal(&line.words, line.until, Style::Slam, false);
        assert!(dealt.len() > 1);
        for range in &dealt[..dealt.len() - 1] {
            assert!(!leads_on(&line.words[range.end - 1]), "{dealt:?}");
        }
        let all: Vec<usize> = dealt.iter().cloned().flatten().collect();
        assert_eq!(all, (0..line.words.len()).collect::<Vec<_>>());
    }

    #[test]
    fn guessed_words_come_by_the_phrase_on_the_beat() {
        let mut guessed = line("every time I'm getting money, nobody can tell me", 1.02, 0.22);
        guessed.heard = false;
        let mut analysis = analysis(0.9);
        analysis.beats = (0..20).map(|beat| f64::from(beat) * 0.5).collect();
        let font = Font::parse(super::super::BOLD).expect("the font");
        let mut letters = Letters::new(font, ('!'..='z').chain([' ']));
        let stage = Stage::new(&[guessed], &analysis, &Direction::default(), &mut letters);
        assert!((1..=3).contains(&stage.cards.len()), "{}", stage.cards.len());
        assert_eq!(stage.cards[0].start, 1.02, "the line's own time");
        for card in &stage.cards {
            let last = card.words.last().unwrap().start;
            assert!(last - card.start < 0.3, "its words come together");
        }
        for card in &stage.cards[1..] {
            let off = (card.start * 4.0).fract().min(1.0 - (card.start * 4.0).fract()) / 4.0;
            assert!(off < 0.001, "{} is off the beat", card.start);
        }
        assert_eq!(stage.hits.len(), stage.cards.len(), "a phrase hits once");
    }

    #[test]
    fn cards_stay_on_the_screen_while_they_are_read() {
        let lines = [
            line("I was living on the floors, didn't stop, ayy", 1.0, 0.25),
            line("if I give them everything and they don't love me", 5.0, 0.2),
            line("IDK IDK", 8.0, 0.4),
            line("extraordinarily", 10.0, 0.9),
        ];
        for drive in [0.95, 0.5, 0.2] {
            let (stage, letters) = stage(&lines, drive);
            for card in &stage.cards {
                let last = card.words.last().unwrap().start;
                for step in 0..8 {
                    let t = last + (card.out - last) * f64::from(step) / 8.0;
                    for word in &card.words {
                        // Once the word has settled.
                        if t < word.start + 0.15 {
                            continue;
                        }
                    }
                    if t < last + 0.15 {
                        continue;
                    }
                    for letter in stage.letters(t, 1.0, &letters) {
                        if letter.outline > 0.0 {
                            continue;
                        }
                        let [x, y] = seen(&letter.place);
                        assert!(x.abs() < 0.97 && y.abs() < 0.92, "{x} {y} at {t}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_card_leaves_as_the_next_one_hits() {
        let lines = [line("get out of", 1.0, 0.2), line("my way", 1.6, 0.4)];
        let (stage, letters) = stage(&lines, 0.95);
        assert!(stage.cards[0].out <= stage.cards[1].start);
        let late = stage.cards[0].out + Style::Slam.exit() + 0.01;
        assert!(stage.cards[1].out > late);
        let shown = stage.letters(late, 0.0, &letters);
        let words: usize = stage.cards[1]
            .words
            .iter()
            .filter(|word| word.start - 0.1 < late)
            .map(|word| word.letters.len())
            .sum();
        assert_eq!(shown.iter().filter(|l| l.outline == 0.0).count(), words);
    }

    #[test]
    fn nothing_shows_or_dims_in_a_long_break() {
        let (stage, letters) = stage(&[line("hey you", 1.0, 0.3), line("again", 15.0, 0.4)], 0.9);
        assert!(stage.letters(8.0, 1.0, &letters).is_empty());
        assert_eq!(stage.effect(8.0).dim, 0.0);
        assert!(!stage.shows(8.0));
    }

    #[test]
    fn a_place_undone_is_where_it_started() {
        let place = Place::at([0.3, -0.2, 1.0])
            .turned([0.3, 1.0, -0.4])
            .scaled(1.7);
        let back = place.inside(place.point([0.2, 0.5, -0.1]));
        for (a, b) in back.iter().zip([0.2, 0.5, -0.1]) {
            assert!((a - b).abs() < 1e-4);
        }
    }
}
