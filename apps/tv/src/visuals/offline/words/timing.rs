//! When each word is sung. Most timed lyrics only say when a line starts,
//! so the words inside it are placed by ear: each starts on an onset of the
//! voice (a jump in the song's middle frequencies), as near as it can to
//! where the words' syllables, spread over the line at the pace the song is
//! sung, would put it. The line as a whole is fitted at once, so one loud
//! drum can't pull a word out of its place. Such a time is a guess, a quarter
//! of them over 0.3 s out (against an aligned voice, on ten songs), so the
//! line says so (`Line::heard`), and the words come in by the phrase
//! (`stage.rs`).

use std::ops::Range;

use crate::catalog::{Analysis, LyricLine};

/// One sung word, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    /// An ad-lib: sung behind the line, written in brackets.
    pub aside: bool,
}

/// One sung line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
    /// Each word's time was heard, not guessed.
    pub heard: bool,
    /// When the next line starts, or the singing stops.
    pub until: f64,
}

/// Samples between two onset values, and in each one's window.
const HOP: usize = 256;
const WINDOW: usize = 1024;
/// The voice's band: above the kick and the bass, below the cymbals.
const VOICE_HZ: Range<f32> = 220.0..3800.0;
/// A syllable at the slowest pace a song is sung at. A slower line is a
/// line with a long rest after it.
const SLOWEST_PACE: f64 = 1.5;
/// A word's last syllable is held this long, at most.
const HELD: f64 = 0.42;
/// A line's written time is about this far off, at most, either way.
const LINE_EARLY: f64 = 0.12;
const LINE_LATE: f64 = 0.30;
/// Two words never start closer than this.
const CLOSEST: f64 = 0.06;

/// How strongly the voice starts something at each moment.
pub struct Onsets {
    step: f64,
    strength: Vec<f32>,
}

impl Onsets {
    /// Listens to `samples` (mono, `rate` a second).
    pub fn hear(samples: &[f32], rate: u32) -> Self {
        let rate = rate as f32;
        let bins = (VOICE_HZ.start * WINDOW as f32 / rate) as usize
            ..(VOICE_HZ.end * WINDOW as f32 / rate) as usize;
        let hann: Vec<f32> = (0..WINDOW)
            .map(|index| {
                0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / WINDOW as f32).cos()
            })
            .collect();
        let mut before = vec![0.0f32; bins.len()];
        let mut flux = Vec::with_capacity(samples.len() / HOP + 1);
        for center in (0..samples.len()).step_by(HOP) {
            let mut real: Vec<f32> = (0..WINDOW)
                .map(|index| {
                    (center + index)
                        .checked_sub(WINDOW / 2)
                        .and_then(|at| samples.get(at))
                        .map_or(0.0, |sample| sample * hann[index])
                })
                .collect();
            let mut imaginary = vec![0.0; WINDOW];
            crate::visualizer::fft(&mut real, &mut imaginary);
            let mut sum = 0.0;
            for (bin, before) in bins.clone().zip(&mut before) {
                // Compressed, so a quiet consonant counts beside a loud chord.
                let level = (1.0 + 40.0 * real[bin].hypot(imaginary[bin])).ln();
                sum += (level - *before).max(0.0);
                *before = level;
            }
            flux.push(sum / bins.len() as f32);
        }
        // Against what is usual around each moment (a second and a half).
        let step = f64::from(HOP as u32) / f64::from(rate);
        let reach = (0.75 / step) as usize;
        let mut sums = vec![0.0f64];
        for value in &flux {
            sums.push(sums[sums.len() - 1] + f64::from(*value));
        }
        let strength = (0..flux.len())
            .map(|at| {
                let (from, to) = (at.saturating_sub(reach), (at + reach).min(flux.len()));
                let usual = (sums[to] - sums[from]) / (to - from).max(1) as f64;
                (flux[at] / (usual as f32 * 2.5 + 0.02)).min(2.0)
            })
            .collect();
        Self { step, strength }
    }

    /// The moments in `range` where something starts, and how strongly.
    fn peaks(&self, range: Range<f64>) -> Vec<(f64, f64)> {
        let from = ((range.start / self.step).max(1.0)) as usize;
        let to = ((range.end / self.step).max(0.0) as usize).min(self.strength.len().max(1) - 1);
        (from..to)
            .filter(|at| {
                let here = self.strength[*at];
                here > 0.45 && here >= self.strength[at - 1] && here > self.strength[at + 1]
            })
            // A jump shows in the window half a hop before its middle.
            .map(|at| (at as f64 * self.step, f64::from(self.strength[at])))
            .collect()
    }
}

/// How many syllables a word has, about: its groups of vowels.
pub fn syllables(word: &str) -> usize {
    let lower = word.to_lowercase();
    let vowel = |c: char| "aeiouyàáâãäåèéêëìíîïòóôõöùúûüýœæаеёиоуыэюя".contains(c);
    let mut count = 0;
    let mut inside = false;
    for character in lower.chars() {
        let now = vowel(character);
        if now && !inside {
            count += 1;
        }
        inside = now;
    }
    let letters: Vec<char> = lower.chars().filter(|c| c.is_alphabetic()).collect();
    // A silent final e ("time"), but not "the" or "table".
    if count > 1
        && let [.., a, b, 'e'] = letters[..]
        && !vowel(b)
        && !(b == 'l' && !vowel(a))
    {
        count -= 1;
    }
    // Figures are said out loud: "29" is three.
    let digits = lower.chars().filter(char::is_ascii_digit).count();
    (count + digits + digits / 2).max(1)
}

/// The words of a written line. Those in brackets are ad-libs.
fn split(text: &str) -> Vec<(String, bool)> {
    let mut aside = false;
    text.split_whitespace()
        .filter_map(|written| {
            let opens = written.contains(['(', '[']);
            let closes = written.contains([')', ']']);
            let inside = aside || opens;
            aside = inside && !closes;
            let word: String = written
                .chars()
                .filter(|c| !"()[]{}*\"“”".contains(*c))
                .collect();
            word.chars()
                .any(char::is_alphanumeric)
                .then_some((word, inside))
        })
        .collect()
}

/// The lines of `lines` that are `chosen`, with their words timed.
pub fn time(
    lines: &[LyricLine],
    chosen: &[bool],
    onsets: &Onsets,
    analysis: &Analysis,
) -> Vec<Line> {
    let until = |index: usize| {
        lines
            .get(index + 1)
            .map_or(analysis.duration_seconds, |next| next.start_seconds)
    };
    // The pace the song is sung at, from its lines that fill their time: a
    // third of the way up, since the rest end in a pause.
    let mut paces: Vec<f64> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let count: usize = split(&line.text).iter().map(|(word, _)| syllables(word)).sum();
            let pace = (until(index) - line.start_seconds) / count.max(1) as f64;
            (count >= 3 && pace < SLOWEST_PACE).then_some(pace)
        })
        .collect();
    paces.sort_by(f64::total_cmp);
    let pace = paces.get((paces.len() as f64 * 0.35) as usize).copied().unwrap_or(0.26);
    let sixteenth = 60.0 / analysis.tempo.max(40.0) / 4.0;

    lines
        .iter()
        .enumerate()
        .filter(|(index, line)| chosen[*index] && !line.text.trim().is_empty())
        .filter_map(|(index, line)| {
            let end = until(index);
            let heard = !line.words.is_empty();
            let words = if heard {
                written(line, end)
            } else {
                fit(line, end, pace, sixteenth, onsets, analysis)
            };
            (!words.is_empty()).then_some(Line {
                words,
                heard,
                until: end,
            })
        })
        .collect()
}

/// The words of a line timed word by word already.
fn written(line: &LyricLine, end: f64) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut aside = false;
    for word in &line.words {
        let opens = word.text.contains(['(', '[']);
        let inside = aside || opens;
        aside = inside && !word.text.contains([')', ']']);
        for (text, _) in split(&word.text) {
            words.push(Word {
                text,
                start: word.start_seconds,
                end,
                aside: inside,
            });
        }
    }
    close(&mut words, end);
    words
}

/// Each word ends as the next starts, or when its syllables run out.
fn close(words: &mut [Word], end: f64) {
    for index in 0..words.len() {
        let next = words.get(index + 1).map_or(end, |next| next.start);
        let sung = syllables(&words[index].text) as f64 * HELD + 0.1;
        words[index].end = next.min(words[index].start + sung);
    }
}

/// Places a line's words: the likeliest choice of onsets, all at once.
fn fit(
    line: &LyricLine,
    end: f64,
    pace: f64,
    sixteenth: f64,
    onsets: &Onsets,
    analysis: &Analysis,
) -> Vec<Word> {
    let texts = split(&line.text);
    if texts.is_empty() {
        return Vec::new();
    }
    let begin = line.start_seconds;
    // Each word's share of the line: its syllables, and a little for
    // starting one at all.
    let weights: Vec<f64> = texts
        .iter()
        .map(|(word, _)| syllables(word) as f64 + 0.3 + f64::from(word.ends_with(',')) * 0.7)
        .collect();
    let total: f64 = weights.iter().sum();
    let room = (end - begin).max(0.2);
    let each = (room * 0.94 / total).min(pace * 1.25);
    let mut at = begin;
    let expected: Vec<f64> = weights
        .iter()
        .map(|weight| {
            let start = at;
            at += weight * each;
            start
        })
        .collect();

    // Where each word may start, what each place costs, and the best way
    // to each from the word before.
    let grid = |time: f64| {
        let beat = analysis.beats.partition_point(|beat| *beat <= time);
        let from = analysis.beats.get(beat.max(1) - 1).copied().unwrap_or(0.0);
        let off = ((time - from) / sixteenth).rem_euclid(1.0);
        off.min(1.0 - off) * sixteenth
    };
    let spread = (each * 1.6).clamp(0.10, 0.6);
    let mut layers: Vec<Vec<(f64, f64, usize)>> = Vec::new();
    for (index, expected_at) in expected.iter().enumerate() {
        let range = if index == 0 {
            begin - LINE_EARLY..begin + LINE_LATE
        } else {
            expected_at - spread * 1.6..(expected_at + spread * 1.6).min(end - 0.03)
        };
        let mut places = onsets.peaks(range.clone());
        // It may start where nothing is heard to.
        places.push((*expected_at, 0.0));
        let layer = places
            .into_iter()
            .filter(|(time, _)| range.contains(time) || *time == *expected_at)
            .filter_map(|(time, strength)| {
                let off = (time - expected_at) / if index == 0 { 0.14 } else { spread };
                let own = 0.35 * off * off - 1.1 * strength + 0.6 * grid(time) / sixteenth;
                if index == 0 {
                    return Some((time, own, 0));
                }
                let wanted = expected_at - expected[index - 1];
                layers[index - 1]
                    .iter()
                    .enumerate()
                    .filter(|(_, (before, _, _))| time - before >= CLOSEST)
                    .map(|(from, (before, cost, _))| {
                        // Too short by half is as bad as twice too long.
                        let ratio = ((time - before) / wanted.max(0.05)).ln();
                        (from, cost + 1.6 * ratio * ratio)
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(from, cost)| (time, own + cost, from))
            })
            .collect::<Vec<_>>();
        if layer.is_empty() {
            // No way through (words on top of each other): as expected.
            layers.clear();
            break;
        }
        layers.push(layer);
    }
    let mut starts = expected;
    if let Some(last) = layers.last() {
        let mut at = (0..last.len())
            .min_by(|a, b| last[*a].1.total_cmp(&last[*b].1))
            .unwrap_or(0);
        for (index, layer) in layers.iter().enumerate().rev() {
            starts[index] = layer[at].0;
            at = layer[at].2;
        }
    }
    let mut words: Vec<Word> = texts
        .into_iter()
        .zip(starts)
        .map(|((text, aside), start)| Word {
            text,
            start: start.max(0.0),
            end,
            aside,
        })
        .collect();
    close(&mut words, end);
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, text: &str) -> LyricLine {
        LyricLine {
            start_seconds: start,
            text: text.to_owned(),
            words: Vec::new(),
        }
    }

    fn analysis(duration: f64) -> Analysis {
        let beats: Vec<f64> = (0..(duration * 2.0) as usize)
            .map(|beat| beat as f64 / 2.0)
            .collect();
        serde_json::from_value(serde_json::json!({
            "videoId": "test", "durationSeconds": duration, "tempo": 120.0,
            "beats": beats, "downbeats": [], "sections": [], "drops": [], "accents": [],
            "energyStepSeconds": 0.1, "energy": [],
        }))
        .expect("an analysis")
    }

    /// Bursts of a voice-like tone at `starts`.
    fn sung(starts: &[f64], seconds: f64) -> Vec<f32> {
        const RATE: f64 = 44_100.0;
        let mut samples = vec![0.0f32; (seconds * RATE) as usize];
        for start in starts {
            for index in 0..(0.12 * RATE) as usize {
                let at = (start * RATE) as usize + index;
                let t = index as f64 / RATE;
                if let Some(sample) = samples.get_mut(at) {
                    *sample += ((t * 700.0 * std::f64::consts::TAU).sin()
                        * (1.0 - t / 0.12)
                        * 0.4) as f32;
                }
            }
        }
        samples
    }

    #[test]
    fn syllables_are_counted_about_right() {
        for (word, count) in [
            ("I", 1),
            ("living", 2),
            ("everything", 4),
            ("time", 1),
            ("table", 2),
            ("don't", 1),
            ("the", 1),
        ] {
            assert_eq!(syllables(word), count, "{word}");
        }
    }

    #[test]
    fn words_land_on_the_voice() {
        // Sung unevenly: a guess by syllables alone misses by up to 0.15 s.
        let starts = [1.0, 1.25, 1.75, 2.0, 2.5];
        let onsets = Onsets::hear(&sung(&starts, 5.0), 44_100);
        let lines = [line(1.05, "one two three four five"), line(3.0, "")];
        let timed = time(&lines, &vec![true; lines.len()], &onsets, &analysis(5.0));
        assert_eq!(timed.len(), 1);
        for (word, start) in timed[0].words.iter().zip(starts) {
            assert!(
                (word.start - start).abs() < 0.03,
                "{} at {:.3}, sung at {start}",
                word.text,
                word.start
            );
        }
    }

    #[test]
    fn words_stay_in_order_inside_the_line_even_in_silence() {
        let onsets = Onsets::hear(&vec![0.0; 44_100 * 6], 44_100);
        let lines = [
            line(1.0, "a line nobody can hear (no, no)"),
            line(2.0, "and the next one"),
        ];
        let timed = time(&lines, &vec![true; lines.len()], &onsets, &analysis(6.0));
        let starts: Vec<f64> = timed[0].words.iter().map(|word| word.start).collect();
        assert!(starts.is_sorted() && starts[0] >= 0.9 && *starts.last().unwrap() < 2.0);
        assert!(timed[0].words.iter().all(|word| word.end > word.start));
        assert_eq!(
            timed[0].words.iter().filter(|word| word.aside).count(),
            2,
            "the words in brackets are ad-libs"
        );
    }

    #[test]
    fn a_long_rest_after_a_line_does_not_stretch_it() {
        let onsets = Onsets::hear(&vec![0.0; 44_100 * 12], 44_100);
        let timed = time(
            &[line(1.0, "four words and done"), line(11.0, "")],
            &[true; 2],
            &onsets,
            &analysis(12.0),
        );
        assert!(timed[0].words.last().unwrap().end < 4.0);
    }
}
