//! Scoring the singer against the song's chart.
//!
//! The phone sends the singer's pitch about thirty times a second, each
//! reading stamped with how long before sending it was heard. The TV places
//! each on the song's timeline by its own clock, less the time the reading
//! spent on the way (`lag`), which nobody measures: the TV tries every lag
//! up to 0.7 s now and then, keeps the one the singing fits the notes best
//! at, and scores everything again when it moves. A reading inside a note
//! counts in full within a semitone of it, in whichever octave is nearest
//! (anyone may sing a part an octave up or down), and a little within two.
//!
//! A note is hit in full when three quarters of it is sung on pitch, since
//! consonants and breaths take the rest. Each note is worth its length,
//! golden notes twice, and the whole song 10 000.

use crate::karaoke::{Chart, is_golden};

/// The phone's readings a second.
const READINGS_PER_SECOND: f64 = 1000.0 / 30.0;
/// A note sung on pitch for this share of its length is hit in full.
const FULL_SHARE: f64 = 0.75;
/// Within this many semitones a reading counts in full.
const ON_PITCH: f64 = 1.0;
/// Within this many, a little.
const NEAR_PITCH: f64 = 2.0;
const NEAR_CREDIT: f64 = 0.4;
/// The lag first assumed: the phone's buffer and the Wi-Fi.
const FIRST_LAG: f64 = 0.2;
const MAX_LAG: f64 = 0.7;
const LAG_STEP: f64 = 0.02;
/// The singing the lag is fitted on: the last this many seconds of it.
const FIT_WINDOW: f64 = 20.0;
/// How often the lag is fitted again, in song seconds.
const FIT_EVERY: f64 = 2.0;
/// A lag that fits only this much better is not worth moving to.
const FIT_MARGIN: f64 = 1.1;
/// Fitting needs at least this much credit to go on.
const FIT_MIN_CREDIT: f64 = 12.0;
/// Credit a line needs before it is rated: a few readings on its notes.
const RATED_CREDIT: f64 = 5.0;
/// Readings needed before the singer counts as having sung.
const SANG_READINGS: usize = 45;
/// How long a line's rating shows, in song seconds.
const RATING_SECONDS: f64 = 1.6;
/// A sung pitch shows on the lanes this long after it was heard.
const SUNG_SHOWS_FOR: f64 = 0.3;

#[derive(Debug, Clone)]
struct NoteScore {
    start: f64,
    end: f64,
    midi: f64,
    weight: f64,
    credit: f64,
}

impl NoteScore {
    fn hit(&self) -> f64 {
        let expected = (self.end - self.start) * READINGS_PER_SECOND * FULL_SHARE;
        (self.credit / expected.max(1.0)).min(1.0)
    }
}

/// A line's notes, by index, and whether its rating was given.
#[derive(Debug, Clone)]
struct LineScore {
    end: f64,
    notes: std::ops::Range<usize>,
    rated: bool,
}

/// How well the singer sang one song.
#[derive(Debug, Clone)]
pub struct Scorer {
    pub entry_id: String,
    notes: Vec<NoteScore>,
    lines: Vec<LineScore>,
    total_weight: f64,
    /// Every voiced reading: when it was heard by the TV's clock (before
    /// the lag is taken off), and its pitch.
    heard: Vec<(f64, f64)>,
    readings: usize,
    lag: f64,
    next_fit: f64,
    rating: Option<(&'static str, f64)>,
    perfect_lines: usize,
}

/// The song's end, for the results.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub score: u32,
    pub word: &'static str,
    pub perfect_lines: usize,
    pub lines: usize,
}

/// How far `sung` is from `note`, in semitones, in the nearest octave: 0 to 6.
pub fn semitones_off(sung: f64, note: f64) -> f64 {
    let apart = (sung - note).rem_euclid(12.0);
    apart.min(12.0 - apart)
}

fn credit_for(sung: f64, note: f64) -> f64 {
    let off = semitones_off(sung, note);
    if off <= ON_PITCH {
        1.0
    } else if off <= NEAR_PITCH {
        NEAR_CREDIT
    } else {
        0.0
    }
}

/// The word for a score, as the results say it.
pub fn word_for(score: u32) -> &'static str {
    match score {
        9000.. => "Superstar",
        7500.. => "Rock star",
        6000.. => "Natural",
        4000.. => "Getting there",
        _ => "Brave effort",
    }
}

impl Scorer {
    pub fn new(entry_id: String, chart: &Chart) -> Self {
        let notes: Vec<NoteScore> = chart
            .notes
            .iter()
            .map(|note| NoteScore {
                start: note.start_seconds,
                end: note.end_seconds,
                midi: note.midi,
                weight: (note.end_seconds - note.start_seconds)
                    * if is_golden(note) { 2.0 } else { 1.0 },
                credit: 0.0,
            })
            .collect();
        let lines = chart
            .lines
            .iter()
            .map(|line| {
                // The notes whose middles fall in the line.
                let middle = |note: &NoteScore| (note.start + note.end) / 2.0;
                let first = notes
                    .iter()
                    .position(|note| middle(note) >= line.start_seconds - 0.3)
                    .unwrap_or(notes.len());
                let last = notes
                    .iter()
                    .rposition(|note| middle(note) < line.end_seconds)
                    .map_or(first, |index| (index + 1).max(first));
                LineScore {
                    end: line.end_seconds,
                    notes: first..last,
                    rated: false,
                }
            })
            .collect();
        let total_weight = notes.iter().map(|note| note.weight).sum();
        Self {
            entry_id,
            notes,
            lines,
            total_weight,
            heard: Vec::new(),
            readings: 0,
            lag: FIRST_LAG,
            next_fit: 0.0,
            rating: None,
            perfect_lines: 0,
        }
    }

    /// The note sung at `seconds`, if any.
    fn note_at(&self, seconds: f64) -> Option<usize> {
        let after = self.notes.partition_point(|note| note.start <= seconds);
        let index = after.checked_sub(1)?;
        (seconds < self.notes[index].end).then_some(index)
    }

    fn credit(&mut self, heard_at: f64, midi: f64) {
        if let Some(index) = self.note_at(heard_at - self.lag) {
            let note = &mut self.notes[index];
            note.credit += credit_for(midi, note.midi);
        }
    }

    /// Readings from the phone, arriving now, when the song is at
    /// `song_seconds` by the TV's clock: `(msAgo, midi)`.
    pub fn hear(&mut self, song_seconds: f64, samples: &[(f64, Option<f64>)]) {
        for (ms_ago, midi) in samples {
            self.readings += 1;
            let Some(midi) = midi else { continue };
            let heard_at = song_seconds - ms_ago / 1000.0;
            self.heard.push((heard_at, *midi));
            self.credit(heard_at, *midi);
        }
        if song_seconds >= self.next_fit {
            self.next_fit = song_seconds + FIT_EVERY;
            self.fit_lag(song_seconds);
        }
    }

    /// The credit the recent singing earns at `lag`.
    fn fit(&self, lag: f64, from: f64) -> f64 {
        self.heard
            .iter()
            .rev()
            .take_while(|(at, _)| *at >= from)
            .filter_map(|(at, midi)| {
                self.note_at(at - lag)
                    .map(|index| credit_for(*midi, self.notes[index].midi))
            })
            .sum()
    }

    /// Move to the lag the recent singing fits best, and score it all again.
    fn fit_lag(&mut self, song_seconds: f64) {
        let from = song_seconds - FIT_WINDOW;
        let current = self.fit(self.lag, from);
        let steps = (MAX_LAG / LAG_STEP).round() as usize;
        let (best_lag, best) = (0..=steps)
            .map(|step| step as f64 * LAG_STEP)
            .map(|lag| (lag, self.fit(lag, from)))
            .fold((self.lag, current), |best, candidate| {
                if candidate.1 > best.1 {
                    candidate
                } else {
                    best
                }
            });
        if best < FIT_MIN_CREDIT || best <= current * FIT_MARGIN {
            return;
        }
        self.lag = best_lag;
        for note in &mut self.notes {
            note.credit = 0.0;
        }
        let heard = std::mem::take(&mut self.heard);
        for (at, midi) in &heard {
            self.credit(*at, *midi);
        }
        self.heard = heard;
    }

    /// How much of note `index` (in the chart) the singer hit, 0 to 1.
    pub fn note_hit(&self, index: usize) -> f32 {
        self.notes.get(index).map_or(0.0, |note| note.hit() as f32)
    }

    /// The score so far, out of 10 000 for the whole song.
    pub fn score(&self) -> u32 {
        if self.total_weight <= 0.0 {
            return 0;
        }
        let earned: f64 = self.notes.iter().map(|note| note.weight * note.hit()).sum();
        (10_000.0 * earned / self.total_weight).round() as u32
    }

    /// Whether the singer sang enough of the song to be scored.
    pub fn sang(&self) -> bool {
        self.readings >= SANG_READINGS && !self.heard.is_empty()
    }

    /// The singer's latest pitch, if heard in the last moment before `now`.
    pub fn sung_at(&self, now: f64) -> Option<f64> {
        self.heard
            .last()
            .filter(|(at, _)| now - (at - self.lag) <= SUNG_SHOWS_FOR)
            .map(|(_, midi)| *midi)
    }

    /// The note nearest `now`, to show a sung pitch in its octave.
    pub fn note_near(&self, now: f64) -> Option<f64> {
        let after = self.notes.partition_point(|note| note.start <= now);
        [after.checked_sub(1), Some(after)]
            .into_iter()
            .flatten()
            .filter_map(|index| self.notes.get(index))
            .min_by(|a, b| {
                let distance =
                    |note: &NoteScore| (note.start - now).abs().min((note.end - now).abs());
                distance(a).total_cmp(&distance(b))
            })
            .map(|note| note.midi)
    }

    /// The rating of the line just sung, while it shows: each line is rated
    /// once, after its end and the singing's lag (its last readings are
    /// still on the way), if the singer sang in it. A line nobody sang in
    /// is given up on a second after its end.
    pub fn rating(&mut self, now: f64) -> Option<&'static str> {
        for index in 0..self.lines.len() {
            let line = &self.lines[index];
            if line.rated || now < line.end + self.lag + 0.15 {
                continue;
            }
            let late = now > line.end + self.lag + 1.0;
            let notes = &self.notes[line.notes.clone()];
            let weight: f64 = notes.iter().map(|note| note.weight).sum();
            let sung = notes.iter().map(|note| note.credit).sum::<f64>() >= RATED_CREDIT;
            if !sung && !late {
                continue;
            }
            self.lines[index].rated = true;
            if weight <= 0.0 || !sung || late {
                continue;
            }
            let share = notes
                .iter()
                .map(|note| note.weight * note.hit())
                .sum::<f64>()
                / weight;
            let word = if share >= 0.85 {
                self.perfect_lines += 1;
                "Perfect!"
            } else if share >= 0.65 {
                "Great"
            } else if share >= 0.4 {
                "Good"
            } else {
                "Keep going"
            };
            self.rating = Some((word, now + RATING_SECONDS));
        }
        self.rating
            .filter(|(_, until)| now < *until)
            .map(|(word, _)| word)
    }

    pub fn summary(&self) -> Summary {
        let score = self.score();
        Summary {
            score,
            word: word_for(score),
            perfect_lines: self.perfect_lines,
            lines: self.lines.len(),
        }
    }

    #[cfg(test)]
    fn lag(&self) -> f64 {
        self.lag
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::karaoke::{Line, Note, Word};

    fn chart() -> Chart {
        let note = |start: f64, end: f64, midi: f64| Note {
            start_seconds: start,
            end_seconds: end,
            midi,
        };
        let word = |start: f64, end: f64, text: &str| Word {
            start_seconds: start,
            end_seconds: end,
            text: text.into(),
        };
        Chart {
            video_id: "abcdefghijk".into(),
            tuning: 0.0,
            low: 57.0,
            high: 69.0,
            // Ten seconds of alternating notes, the last one golden.
            notes: (0..10)
                .map(|i| {
                    let start = 10.0 + f64::from(i);
                    note(
                        start,
                        start + if i == 9 { 1.5 } else { 0.8 },
                        if i % 2 == 0 { 60.0 } else { 64.0 },
                    )
                })
                .collect(),
            lines: vec![
                Line {
                    start_seconds: 10.0,
                    end_seconds: 14.8,
                    words: vec![word(10.0, 14.8, "la")],
                },
                Line {
                    start_seconds: 15.0,
                    end_seconds: 20.5,
                    words: vec![word(15.0, 20.5, "la")],
                },
            ],
        }
    }

    /// The chart sung from `from` to `to`, `shift` semitones off, heard
    /// `delay` seconds late, in batches of three readings as the phone sends.
    fn sing(scorer: &mut Scorer, chart: &Chart, from: f64, to: f64, shift: f64, delay: f64) {
        let mut at = from;
        while at < to {
            let batch: Vec<(f64, Option<f64>)> = (0..3)
                .map(|k| {
                    let sung_at = at + f64::from(k) * 0.03;
                    let midi = chart
                        .notes
                        .iter()
                        .find(|note| note.start_seconds <= sung_at && sung_at < note.end_seconds)
                        .map(|note| note.midi + shift);
                    (f64::from(2 - k) * 30.0, midi)
                })
                .collect();
            scorer.hear(at + 0.06 + delay, &batch);
            at += 0.09;
        }
    }

    #[test]
    fn singing_every_note_on_pitch_scores_nearly_all() {
        let chart = chart();
        let mut scorer = Scorer::new("e".into(), &chart);
        sing(&mut scorer, &chart, 9.0, 21.0, 0.0, 0.2);
        assert!(scorer.score() > 9500, "{}", scorer.score());
        assert!(scorer.sang());
        assert_eq!(scorer.summary().word, "Superstar");
        assert!(scorer.note_hit(9) > 0.95);
    }

    #[test]
    fn an_octave_down_counts_and_a_tritone_off_does_not() {
        let chart = chart();
        let mut low = Scorer::new("e".into(), &chart);
        sing(&mut low, &chart, 9.0, 21.0, -12.0, 0.2);
        assert!(low.score() > 9500);
        // A tritone off is as far as can be: what little it earns comes
        // from the lag fitting it near the other notes.
        let mut off = Scorer::new("e".into(), &chart);
        sing(&mut off, &chart, 9.0, 21.0, 6.0, 0.2);
        assert!(off.score() < 2000, "{}", off.score());
        let mut near = Scorer::new("e".into(), &chart);
        sing(&mut near, &chart, 9.0, 21.0, 1.5, 0.2);
        assert!(
            near.score() > 3000 && near.score() < 6000,
            "{}",
            near.score()
        );
    }

    #[test]
    fn finds_the_lag_the_singing_arrives_with() {
        let chart = chart();
        let mut scorer = Scorer::new("e".into(), &chart);
        sing(&mut scorer, &chart, 9.0, 21.0, 0.0, 0.46);
        assert!((scorer.lag() - 0.46).abs() <= 0.03, "lag {}", scorer.lag());
        assert!(scorer.score() > 9000, "{}", scorer.score());
    }

    #[test]
    fn half_the_song_scores_about_half_and_silence_nothing() {
        let chart = chart();
        let mut half = Scorer::new("e".into(), &chart);
        sing(&mut half, &chart, 9.0, 15.0, 0.0, 0.2);
        let score = half.score();
        assert!(score > 3000 && score < 5500, "{score}");
        let quiet = Scorer::new("e".into(), &chart);
        assert_eq!(quiet.score(), 0);
        assert!(!quiet.sang());
    }

    #[test]
    fn rates_each_line_once_after_it_ends() {
        let chart = chart();
        let mut scorer = Scorer::new("e".into(), &chart);
        sing(&mut scorer, &chart, 9.0, 15.0, 0.0, 0.2);
        assert_eq!(scorer.rating(14.9), None, "waits for the lag");
        assert_eq!(scorer.rating(15.2), Some("Perfect!"));
        assert_eq!(scorer.rating(16.0), Some("Perfect!"));
        assert_eq!(scorer.rating(17.0), None);
        // The second line wasn't sung: no rating for it.
        assert_eq!(scorer.rating(21.0), None);
        assert_eq!(scorer.rating(22.0), None);
        assert_eq!(scorer.summary().perfect_lines, 1);
    }

    #[test]
    fn shows_the_sung_pitch_for_a_moment() {
        let chart = chart();
        let mut scorer = Scorer::new("e".into(), &chart);
        scorer.hear(10.5, &[(0.0, Some(60.2))]);
        assert_eq!(scorer.sung_at(10.4), Some(60.2));
        assert_eq!(scorer.sung_at(11.5), None);
        assert_eq!(scorer.note_near(10.5), Some(60.0));
        assert_eq!(scorer.note_near(10.95), Some(64.0));
    }

    #[test]
    fn semitones_off_folds_octaves() {
        assert_eq!(semitones_off(72.0, 60.0), 0.0);
        assert!((semitones_off(59.5, 60.0) - 0.5).abs() < 1e-9);
        assert_eq!(semitones_off(66.0, 60.0), 6.0);
        assert_eq!(word_for(9000), "Superstar");
        assert_eq!(word_for(3999), "Brave effort");
    }
}
