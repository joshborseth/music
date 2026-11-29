//! Karaoke mode: the songs coming up separated on the server into their
//! instrumental and vocals, and the stage the TV draws while one plays.
//!
//! While the mode is on, the screen asks the server every few seconds to
//! get the song playing and the next few ready (`/tv/karaoke/prepare`,
//! mirrored from `packages/shared/src/tv.ts`), and hears how far each is.
//! The controller plays a song whose track is made as karaoke and holds
//! one whose track is being made ([`crate::controller::KaraokePlan`]). The
//! stage reads the song's chart (`/tv/karaoke/chart`): the notes the singer
//! sang, drawn as lanes scrolling past a line, and the lyrics, lit word by
//! word.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::controller::KaraokePlan;
use crate::view::View;

/// Songs from the one playing that the server gets ready ahead.
pub const SONGS_AHEAD: usize = 4;
/// How often the screen asks how the songs stand.
pub const POLL_EVERY: Duration = Duration::from_secs(3);

/// The guide vocal's levels, cycled from the song menu.
pub const GUIDE_LEVELS: [(f32, &str); 3] = [(0.0, "off"), (0.25, "quiet"), (0.6, "loud")];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum TrackState {
    Ready,
    Separating,
    Queued,
    Failed,
    Unavailable,
}

/// How far one song's karaoke track is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeTrack {
    pub video_id: String,
    pub state: TrackState,
    /// 0 to 1 while separating.
    pub progress: f64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct KaraokeTracks {
    pub tracks: Vec<KaraokeTrack>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokePrepare {
    pub video_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub start_seconds: f64,
    pub end_seconds: f64,
    /// Fractional MIDI note number.
    pub midi: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub words: Vec<Word>,
}

/// A song's karaoke chart: its notes, and its lyrics timed word by word.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    pub video_id: String,
    /// How far the recording sits from concert pitch, in semitones.
    pub tuning: f64,
    pub low: f64,
    pub high: f64,
    pub notes: Vec<Note>,
    pub lines: Vec<Line>,
}

/// A singer's score for a song, sent when it ends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeScore {
    pub video_id: String,
    pub singer: String,
    pub score: u32,
}

/// The singer's best for the song with this score, and before it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KaraokeBest {
    pub best: f64,
    pub previous_best: Option<f64>,
}

/// Karaoke mode's state on the screen.
#[derive(Debug, Default)]
pub struct Karaoke {
    pub enabled: bool,
    /// Index into [`GUIDE_LEVELS`].
    pub guide: usize,
    tracks: HashMap<String, KaraokeTrack>,
    /// The chart asked for, by videoId, once it has come.
    pub chart: Option<(String, Option<Chart>)>,
    last_poll: Option<Instant>,
    pub polling: bool,
}

impl Karaoke {
    /// The songs to get ready: the one playing, then the next few.
    pub fn wanted(view: &View) -> Vec<String> {
        let Some(current) = view.current else {
            return Vec::new();
        };
        view.queue
            .iter()
            .skip(current)
            .take(SONGS_AHEAD)
            .map(|entry| entry.track.video_id.clone())
            .collect()
    }

    pub fn due(&self, now: Instant) -> bool {
        self.enabled
            && !self.polling
            && self
                .last_poll
                .is_none_or(|at| now.duration_since(at) >= POLL_EVERY)
    }

    pub fn polled(&mut self, now: Instant) {
        self.polling = true;
        self.last_poll = Some(now);
    }

    /// Ask again at the next tick, as when the mode was just turned on.
    pub fn poll_soon(&mut self) {
        self.last_poll = None;
    }

    /// Keeps the server's answer. Returns the reason there is no karaoke at
    /// all on this server, when it says so.
    pub fn on_tracks(&mut self, tracks: Vec<KaraokeTrack>) -> Option<String> {
        self.polling = false;
        let mut unavailable = None;
        for track in tracks {
            if track.state == TrackState::Unavailable {
                unavailable = Some(track.message.clone().unwrap_or_default());
            }
            self.tracks.insert(track.video_id.clone(), track);
        }
        unavailable
    }

    pub fn track(&self, video_id: &str) -> Option<&KaraokeTrack> {
        self.tracks.get(video_id)
    }

    pub fn guide_level(&self) -> f32 {
        GUIDE_LEVELS
            .get(self.guide)
            .map_or(0.0, |(level, _)| *level)
    }

    /// What the controller plays.
    pub fn plan(&self) -> KaraokePlan {
        let ids = |wanted: &[TrackState]| {
            let mut ids: Vec<String> = self
                .tracks
                .values()
                .filter(|track| wanted.contains(&track.state))
                .map(|track| track.video_id.clone())
                .collect();
            ids.sort();
            ids
        };
        KaraokePlan {
            enabled: self.enabled,
            ready: ids(&[TrackState::Ready]),
            waiting: ids(&[TrackState::Queued, TrackState::Separating]),
            guide: self.guide_level(),
        }
    }

    /// The chart for this song, once it has come.
    pub fn chart_for(&self, video_id: &str) -> Option<&Chart> {
        self.chart
            .as_ref()
            .filter(|(id, _)| id == video_id)
            .and_then(|(_, chart)| chart.as_ref())
    }

    /// Whether the chart for this song still needs asking for.
    pub fn needs_chart(&self, video_id: &str) -> bool {
        self.chart.as_ref().is_none_or(|(id, _)| id != video_id)
            && self
                .track(video_id)
                .is_some_and(|track| track.state == TrackState::Ready)
    }
}

// THE STAGE

/// Seconds of notes shown before the line where they are sung.
pub const PAST_SECONDS: f64 = 1.5;
/// Seconds of notes shown after it, coming up.
pub const AHEAD_SECONDS: f64 = 5.0;
/// Semitones of room above and below the song's range.
const LANE_MARGIN: f64 = 2.0;
/// Notes at least this long are golden: worth double, drawn in gold.
const GOLDEN_SECONDS: f64 = 1.2;
/// A line coming after this long without singing gets a count-in.
const COUNT_IN_GAP: f64 = 4.0;
/// Characters a line holds at full size; longer lines shrink to fit.
const FULL_SIZE_CHARS: usize = 26;

/// A note on the stage: when it is sung, and where its lane is, 0 at the
/// top to 1 at the bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct StageNote {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    pub lane: f32,
    pub golden: bool,
}

/// The lines the stage shows: the one being sung (or about to be), lit
/// word by word, and the one after.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StageLines {
    /// Index of the current line in the chart, if any is left.
    pub current: Option<usize>,
    pub next_text: String,
    /// When the count-in ends: the first word of a line after a long gap.
    pub count_in_to: Option<f64>,
    /// How much smaller than full size the current line is drawn.
    pub scale: f32,
}

/// The lanes the song's notes are drawn on: the top and bottom lane, in
/// semitones from the recording's own tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lanes {
    top: f64,
    bottom: f64,
    tuning: f64,
}

impl Lanes {
    pub fn of(chart: &Chart) -> Self {
        let low = (chart.low - chart.tuning).round() - LANE_MARGIN;
        let high = (chart.high - chart.tuning).round() + LANE_MARGIN;
        // At least an octave and a half, so a narrow tune doesn't stretch.
        let middle = (low + high) / 2.0;
        let half = ((high - low) / 2.0).max(9.0);
        Self {
            top: (middle + half).round(),
            bottom: (middle - half).round(),
            tuning: chart.tuning,
        }
    }

    /// Lanes between the top and the bottom, both counted.
    pub fn count(&self) -> f64 {
        self.top - self.bottom + 1.0
    }

    /// Where a pitch sits, 0 at the top lane to 1 at the bottom one. A
    /// pitch outside the range moves by octaves into it.
    pub fn place(&self, midi: f64) -> f32 {
        let mut lane = (midi - self.tuning).round();
        while lane > self.top {
            lane -= 12.0;
        }
        while lane < self.bottom {
            lane += 12.0;
        }
        let span = (self.top - self.bottom).max(1.0);
        ((self.top - lane.min(self.top)) / span) as f32
    }

    /// Where a sung pitch shows: placed like a note, but in the octave
    /// nearest `near` (the note being sung), since anyone may sing a part
    /// an octave up or down. Not rounded to a lane, so it moves smoothly.
    pub fn place_sung(&self, midi: f64, near: f64) -> f32 {
        let shifted = midi + 12.0 * ((near - midi) / 12.0).round();
        let span = (self.top - self.bottom).max(1.0);
        (((self.top - (shifted - self.tuning)) / span).clamp(-0.05, 1.05)) as f32
    }
}

/// The notes in view at `now`.
pub fn notes_in_view(chart: &Chart, lanes: &Lanes, now: f64) -> Vec<StageNote> {
    chart
        .notes
        .iter()
        .enumerate()
        .filter(|(_, note)| {
            note.end_seconds > now - PAST_SECONDS && note.start_seconds < now + AHEAD_SECONDS
        })
        .map(|(index, note)| StageNote {
            index,
            start: note.start_seconds,
            end: note.end_seconds,
            lane: lanes.place(note.midi),
            golden: is_golden(note),
        })
        .collect()
}

pub fn is_golden(note: &Note) -> bool {
    note.end_seconds - note.start_seconds >= GOLDEN_SECONDS
}

/// The lines to show at `now`.
pub fn lines_at(chart: &Chart, now: f64) -> StageLines {
    // The line being sung, or the next one; a line stays a moment after
    // its last word so its end can be seen lit.
    let Some(current) = chart
        .lines
        .iter()
        .position(|line| line.end_seconds + 0.4 > now)
    else {
        return StageLines {
            scale: 1.0,
            ..StageLines::default()
        };
    };
    let line = &chart.lines[current];
    let previous_end = current
        .checked_sub(1)
        .and_then(|index| chart.lines.get(index))
        .map_or(0.0, |line| line.end_seconds);
    let count_in_to = (line.start_seconds - previous_end >= COUNT_IN_GAP
        && line.start_seconds > now)
        .then_some(line.start_seconds);
    let next_text = chart
        .lines
        .get(current + 1)
        .map(|line| text_of(line))
        .unwrap_or_default();
    let chars = text_of(line).chars().count();
    let scale = if chars <= FULL_SIZE_CHARS {
        1.0
    } else {
        (FULL_SIZE_CHARS as f32 / chars as f32).max(0.55)
    };
    StageLines {
        current: Some(current),
        next_text,
        count_in_to,
        scale,
    }
}

pub fn text_of(line: &Line) -> String {
    line.words
        .iter()
        .map(|word| word.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f64, end: f64, midi: f64) -> Note {
        Note {
            start_seconds: start,
            end_seconds: end,
            midi,
        }
    }

    fn line(words: &[(f64, f64, &str)]) -> Line {
        Line {
            start_seconds: words.first().map_or(0.0, |word| word.0),
            end_seconds: words.last().map_or(0.0, |word| word.1),
            words: words
                .iter()
                .map(|(start, end, text)| Word {
                    start_seconds: *start,
                    end_seconds: *end,
                    text: (*text).to_owned(),
                })
                .collect(),
        }
    }

    fn chart() -> Chart {
        Chart {
            video_id: "abcdefghijk".into(),
            tuning: 0.0,
            low: 55.0,
            high: 67.0,
            notes: vec![
                note(10.0, 10.5, 60.0),
                note(10.5, 12.0, 64.0),
                note(20.0, 20.4, 79.0),
            ],
            lines: vec![
                line(&[(10.0, 10.5, "Never"), (10.5, 12.0, "gonna")]),
                line(&[
                    (13.0, 13.5, "give"),
                    (13.5, 14.0, "you"),
                    (14.0, 15.0, "up"),
                ]),
                line(&[(20.0, 21.0, "Never")]),
            ],
        }
    }

    #[test]
    fn decodes_the_shared_fixtures() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/tv");
        let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
        let tracks: KaraokeTracks = serde_json::from_str(&read("karaoke-tracks.json")).unwrap();
        assert_eq!(tracks.tracks.len(), 5);
        assert_eq!(tracks.tracks[1].state, TrackState::Separating);
        assert_eq!(
            tracks.tracks[3].message.as_deref(),
            Some("The song took too long to download")
        );
        let chart: Chart = serde_json::from_str(&read("karaoke-chart.json")).unwrap();
        assert_eq!(chart.notes.len(), 6);
        assert_eq!(text_of(&chart.lines[0]), "I give her all my love");
        let prepare: serde_json::Value =
            serde_json::from_str(&read("karaoke-prepare.json")).unwrap();
        let ours = serde_json::to_value(KaraokePrepare {
            video_ids: vec![
                "5tc0gLSSU1M".into(),
                "ptfBPEQZQAg".into(),
                "uthG86dJ6PQ".into(),
            ],
        })
        .unwrap();
        assert_eq!(ours, prepare);
    }

    #[test]
    fn the_plan_plays_ready_songs_and_holds_ones_being_made() {
        let mut karaoke = Karaoke {
            enabled: true,
            guide: 1,
            ..Karaoke::default()
        };
        let track = |id: &str, state| KaraokeTrack {
            video_id: id.into(),
            state,
            progress: 0.0,
            message: None,
        };
        let unavailable = karaoke.on_tracks(vec![
            track("a", TrackState::Ready),
            track("b", TrackState::Separating),
            track("c", TrackState::Queued),
            track("d", TrackState::Failed),
        ]);
        assert_eq!(unavailable, None);
        let plan = karaoke.plan();
        assert_eq!(plan.ready, vec!["a".to_owned()]);
        assert_eq!(plan.waiting, vec!["b".to_owned(), "c".to_owned()]);
        assert!((plan.guide - 0.25).abs() < 1e-6);
        assert!(plan.plays("a") && !plan.plays("b") && !plan.plays("d"));
        assert!(karaoke.needs_chart("a") && !karaoke.needs_chart("b"));
        karaoke.enabled = false;
        assert!(!karaoke.plan().plays("a"));
        let reason = karaoke.on_tracks(vec![KaraokeTrack {
            message: Some("no model".into()),
            ..track("e", TrackState::Unavailable)
        }]);
        assert_eq!(reason.as_deref(), Some("no model"));
    }

    #[test]
    fn polls_every_few_seconds_one_at_a_time() {
        let mut karaoke = Karaoke {
            enabled: true,
            ..Karaoke::default()
        };
        let start = Instant::now();
        assert!(karaoke.due(start));
        karaoke.polled(start);
        assert!(!karaoke.due(start + POLL_EVERY * 2), "waits for the answer");
        karaoke.on_tracks(Vec::new());
        assert!(!karaoke.due(start + Duration::from_secs(1)));
        assert!(karaoke.due(start + POLL_EVERY));
        karaoke.enabled = false;
        assert!(!karaoke.due(start + POLL_EVERY * 3));
    }

    #[test]
    fn lanes_cover_the_range_and_fold_octaves_in() {
        let chart = chart();
        let lanes = Lanes::of(&chart);
        assert_eq!(lanes.count(), 19.0);
        assert_eq!(lanes.place(70.0), 0.0);
        assert_eq!(lanes.place(52.0), 1.0);
        // 79 is above the top: it shows an octave down, at 67.
        assert_eq!(lanes.place(79.0), lanes.place(67.0));
        // A singer an octave below the note shows on the note's lane.
        assert!((lanes.place_sung(48.0, 60.0) - lanes.place(60.0)).abs() < 1e-6);
        assert!(lanes.place_sung(60.5, 60.0) > lanes.place(61.0));
    }

    #[test]
    fn shows_the_notes_around_now() {
        let chart = chart();
        let lanes = Lanes::of(&chart);
        let notes = notes_in_view(&chart, &lanes, 11.0);
        assert_eq!(
            notes.iter().map(|note| note.index).collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert!(!notes[0].golden && notes[1].golden);
        assert_eq!(notes_in_view(&chart, &lanes, 16.0).len(), 1);
    }

    #[test]
    fn lines_follow_the_song_with_a_count_in_after_a_gap() {
        let chart = chart();
        let first = lines_at(&chart, 5.0);
        assert_eq!(first.current, Some(0));
        assert_eq!(first.next_text, "give you up");
        assert_eq!(first.count_in_to, Some(10.0));
        assert_eq!(
            lines_at(&chart, 12.2).current,
            Some(0),
            "lingers lit a moment"
        );
        let second = lines_at(&chart, 12.5);
        assert_eq!(second.current, Some(1));
        assert_eq!(second.count_in_to, None, "a short gap needs no count-in");
        assert_eq!(lines_at(&chart, 16.0).count_in_to, Some(20.0));
        assert_eq!(lines_at(&chart, 30.0).current, None);
    }

    #[test]
    fn long_lines_shrink() {
        let mut chart = chart();
        chart.lines[0] = line(&[(1.0, 2.0, "a-very-long-line-that-goes-on-and-on-and-on")]);
        assert!(lines_at(&chart, 0.0).scale < 1.0);
        assert!(lines_at(&chart, 0.0).scale >= 0.55);
    }
}
