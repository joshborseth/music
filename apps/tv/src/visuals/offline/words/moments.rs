//! Which of a song's lines are drawn. Words over a whole song stop being an
//! event, so by default only the hook and the big moments get them, unless
//! whoever plans the film asks for more, for fewer, or for lines by name.

use std::collections::HashMap;

use super::super::script::{Script, Show};
use crate::catalog::{Analysis, LyricLine, SectionKind};

/// A line may be written this much before the section it opens.
const EARLY: f64 = 0.5;
/// A line sung this often is the hook, wherever it is sung.
const OFTEN: usize = 3;
/// A landing this big is a moment.
const BIG_LANDING: f32 = 0.5;
/// The words of a landing start within this many bars of it, and are this
/// many lines.
const LANDING_BARS: f64 = 2.0;
const LANDING_LINES: usize = 2;

/// Whether each of `script`'s lines is drawn.
pub fn chosen(script: &Script, analysis: &Analysis) -> Vec<bool> {
    let lines = &script.lines;
    match script.show {
        Show::All => vec![true; lines.len()],
        Show::None => vec![false; lines.len()],
        Show::Lines => (0..lines.len())
            .map(|index| script.shown_lines.contains(&index))
            .collect(),
        Show::Hook => {
            let hook = hook(lines, analysis);
            if hook.contains(&true) {
                hook
            } else {
                or_all(moments(lines, analysis))
            }
        }
        Show::Moments => or_all(moments(lines, analysis)),
        Show::Auto => or_all(
            hook(lines, analysis)
                .into_iter()
                .zip(moments(lines, analysis))
                .map(|(hook, moment)| hook || moment)
                .collect(),
        ),
    }
}

/// A song in which nothing stands out shows every line.
fn or_all(chosen: Vec<bool>) -> Vec<bool> {
    if chosen.contains(&true) {
        chosen
    } else {
        vec![true; chosen.len()]
    }
}

/// The hook: what a chorus or a drop sings that comes back in the song, and
/// any line that keeps coming back. Never a chorus for being one: the
/// analysis calls a loud stretch of a rap that, and nothing in it repeats.
fn hook(lines: &[LyricLine], analysis: &Analysis) -> Vec<bool> {
    let sung: Vec<String> = lines.iter().map(|line| plain(&line.text)).collect();
    let mut times: HashMap<&str, usize> = HashMap::new();
    for line in sung.iter().filter(|line| !line.is_empty()) {
        *times.entry(line).or_default() += 1;
    }
    let often = |index: usize| times.get(sung[index].as_str()).copied().unwrap_or(0);
    let in_chorus = |index: usize| {
        let at = lines[index].start_seconds + EARLY;
        analysis.sections.iter().any(|section| {
            matches!(section.kind, SectionKind::Chorus | SectionKind::Drop)
                && (section.start_seconds..section.end_seconds).contains(&at)
        })
    };
    let pick = |is: &dyn Fn(usize) -> bool| -> Vec<bool> { (0..lines.len()).map(is).collect() };
    let repeated = pick(&|index| often(index) >= OFTEN || (often(index) >= 2 && in_chorus(index)));
    if repeated.contains(&true) {
        return repeated;
    }
    pick(&|index| often(index) >= 2)
}

/// The big moments: the climax, and the first words of each drop and each
/// big landing.
fn moments(lines: &[LyricLine], analysis: &Analysis) -> Vec<bool> {
    let mut chosen: Vec<bool> =
        lines
            .iter()
            .map(|line| {
                let at = line.start_seconds + EARLY;
                !plain(&line.text).is_empty()
                    && analysis.choreography.climax.as_ref().is_some_and(|climax| {
                        (climax.start_seconds..climax.end_seconds).contains(&at)
                    })
            })
            .collect();
    let bar = 4.0 * 60.0 / analysis.tempo.max(40.0);
    let landings = analysis
        .choreography
        .builds
        .iter()
        .filter(|build| build.strength >= BIG_LANDING)
        .map(|build| build.land_seconds)
        .chain(analysis.drops.iter().copied());
    for landing in landings {
        let words = landing - EARLY..landing + bar * LANDING_BARS;
        let first = lines
            .iter()
            .position(|line| words.contains(&line.start_seconds) && !plain(&line.text).is_empty());
        if let Some(first) = first {
            for (line, chosen) in lines
                .iter()
                .zip(&mut chosen)
                .skip(first)
                .take(LANDING_LINES)
            {
                *chosen |= !plain(&line.text).is_empty()
                    && line.start_seconds < landing + bar * LANDING_BARS * 2.0;
            }
        }
    }
    chosen
}

/// A line as it is compared: its words alone, without ad-libs.
fn plain(text: &str) -> String {
    let mut depth = 0usize;
    let kept: String = text
        .chars()
        .filter(|character| {
            match character {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth = depth.saturating_sub(1);
                    return false;
                }
                _ => {}
            }
            depth == 0
        })
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric() || character.is_whitespace())
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verse, chorus, verse, chorus, outro: ten seconds each, with a drop
    /// at the second chorus and the climax in its second half.
    fn analysis() -> Analysis {
        let section = |start: f64, kind: &str| {
            serde_json::json!({"startSeconds": start, "endSeconds": start + 10.0,
                               "kind": kind, "group": 1, "energy": 1.0})
        };
        serde_json::from_value(serde_json::json!({
            "videoId": "test", "durationSeconds": 50.0, "tempo": 120.0,
            "beats": [], "downbeats": [], "drops": [], "accents": [],
            "sections": [section(0.0, "Verse"), section(10.0, "Chorus"), section(20.0, "Verse"),
                         section(30.0, "Chorus"), section(40.0, "Outro")],
            "energyStepSeconds": 0.1, "energy": [], "drive": 0.8,
            "choreography": {
                "climax": {"startSeconds": 35.0, "endSeconds": 40.0, "landSeconds": 35.0},
                "builds": [{"startSeconds": 16.0, "landSeconds": 20.0, "strength": 0.9}],
                "breaths": [], "strobes": [], "transitions": [],
            },
        }))
        .expect("an analysis")
    }

    const SONG: [(f64, &str); 11] = [
        (1.0, "Walking down the road"),
        (5.0, "Nobody around"),
        (9.8, "I don't know"),
        (14.0, "Where to go (go)"),
        (20.2, "Second verse begins"),
        (22.0, "It goes on"),
        (25.0, "And on it goes"),
        (30.1, "I don't know,"),
        (33.0, "Where to go"),
        (36.0, "Only sung the once"),
        (41.0, ""),
    ];

    fn shown(show: Show, song: &[(f64, &str)]) -> Vec<usize> {
        let script = Script {
            lines: song
                .iter()
                .map(|(start_seconds, text)| LyricLine {
                    start_seconds: *start_seconds,
                    text: (*text).to_owned(),
                    words: Vec::new(),
                })
                .collect(),
            show,
            shown_lines: vec![1, 99],
            ..Script::default()
        };
        chosen(&script, &analysis())
            .iter()
            .enumerate()
            .filter_map(|(index, shown)| shown.then_some(index))
            .collect()
    }

    #[test]
    fn the_hook_is_what_the_choruses_sing_again() {
        // Written just before its section, with an ad-lib, with a comma.
        assert_eq!(shown(Show::Hook, &SONG), [2, 3, 7, 8]);
    }

    #[test]
    fn the_moments_are_the_climax_and_the_words_of_a_landing() {
        assert_eq!(shown(Show::Moments, &SONG), [4, 5, 9]);
    }

    #[test]
    fn a_song_without_a_hook_shows_its_moments_not_its_whole_chorus() {
        let song: Vec<(f64, &str)> = SONG
            .iter()
            .filter(|(start, _)| !(30.0..35.0).contains(start))
            .copied()
            .collect();
        assert_eq!(shown(Show::Hook, &song), shown(Show::Moments, &song));
        assert_eq!(shown(Show::Auto, &song), [4, 5, 7]);
    }

    #[test]
    fn by_default_both_show() {
        assert_eq!(shown(Show::Auto, &SONG), [2, 3, 4, 5, 7, 8, 9]);
    }

    #[test]
    fn an_agent_can_name_the_lines_or_want_all_or_none() {
        assert_eq!(shown(Show::Lines, &SONG), [1]);
        assert_eq!(shown(Show::All, &SONG).len(), SONG.len());
        assert!(shown(Show::None, &SONG).is_empty());
    }

    #[test]
    fn a_song_where_nothing_stands_out_shows_every_line() {
        let song = [(1.0, "One"), (3.0, "Two"), (5.0, "Three")];
        for show in [Show::Auto, Show::Hook, Show::Moments] {
            assert_eq!(shown(show, &song), [0, 1, 2]);
        }
    }
}
