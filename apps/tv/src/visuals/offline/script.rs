//! What a film is told beyond the song's own analysis (`--script`, which
//! `apps/server/src/film/script.ts` writes): the song's timed lines, and the
//! plan an agent made for how it should look. Everything but the lines may
//! be left out, and then the song decides for itself.

use serde::Deserialize;

use super::super::director::SCENES;
use super::super::music::USUAL_INTENSITY;
use crate::catalog::{LyricLine, Section};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Script {
    /// None shows no words.
    pub lines: Vec<LyricLine>,
    /// Which of them are drawn.
    pub show: Show,
    /// With `Show::Lines`: their places in `lines`.
    pub shown_lines: Vec<usize>,
    pub style: WordStyle,
    /// Words to make the most of.
    pub key_words: Vec<String>,
    /// How wild the scenes get, 0 to 1.
    pub intensity: Option<f32>,
    /// The scenes picked for some of the song's sections.
    pub scenes: Vec<PlannedScene>,
}

/// Which of a song's lines are drawn (`words/moments.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Show {
    /// The hook and the big moments.
    #[default]
    Auto,
    All,
    Hook,
    Moments,
    /// The ones `Script::shown_lines` names.
    Lines,
    None,
}

/// How the words move: one way for the whole song, or each section's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WordStyle {
    #[default]
    Auto,
    Slam,
    Groove,
    Drift,
}

/// A scene for the section `start_seconds` falls in.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedScene {
    pub start_seconds: f64,
    pub scene: String,
}

/// A planned scene's time may be this much before its section.
const EARLY: f64 = 1.0;

impl Script {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|error| error.to_string())
    }

    pub fn intensity(&self) -> f32 {
        self.intensity
            .filter(|intensity| intensity.is_finite())
            .unwrap_or(USUAL_INTENSITY)
            .clamp(0.0, 1.0)
    }

    /// Each section's planned scene, as its place in `SCENES`. A scene this
    /// renderer doesn't have is left to the director.
    pub fn plan(&self, sections: &[Section]) -> Vec<Option<usize>> {
        let mut plan = vec![None; sections.len()];
        for planned in &self.scenes {
            let section = sections
                .iter()
                .rposition(|section| section.start_seconds <= planned.start_seconds + EARLY);
            let scene = SCENES
                .iter()
                .position(|scene| scene.name.eq_ignore_ascii_case(&planned.scene));
            if let (Some(section), Some(scene)) = (section, scene) {
                plan[section] = Some(scene);
            }
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SectionKind;

    /// The server's tests write the same file.
    const FIXTURE: &str = include_str!("../../../../../fixtures/film/script.json");

    fn section(start_seconds: f64) -> Section {
        Section {
            start_seconds,
            end_seconds: start_seconds + 10.0,
            kind: SectionKind::Verse,
            group: 0,
            energy: 0.5,
        }
    }

    #[test]
    fn reads_what_the_server_writes_and_has_every_scene_it_names() {
        let script = Script::parse(FIXTURE.as_bytes()).expect("the fixture");
        assert_eq!(script.show, Show::Lines);
        assert_eq!(script.shown_lines, [1]);
        assert_eq!(script.style, WordStyle::Slam);
        assert_eq!(script.key_words, ["night"]);
        assert_eq!(script.intensity(), 0.5);
        assert_eq!(script.lines.len(), 2);
        // An agent can ask for every scene there is.
        let named: Vec<&str> = script.scenes.iter().map(|at| at.scene.as_str()).collect();
        let all: Vec<&str> = SCENES.iter().map(|scene| scene.name).collect();
        assert_eq!(named, all);
    }

    #[test]
    fn a_script_of_lines_alone_leaves_the_rest_to_the_song() {
        let script = Script::parse(br#"{"lines":[]}"#).expect("a script");
        assert_eq!(script.show, Show::Auto);
        assert_eq!(script.style, WordStyle::Auto);
        assert_eq!(script.intensity(), USUAL_INTENSITY);
        assert_eq!(script.plan(&[section(0.0)]), [None]);
    }

    #[test]
    fn a_planned_scene_goes_to_the_section_its_time_is_in() {
        let script = Script {
            scenes: [(0.0, "Marble"), (9.6, "lasers"), (25.0, "Unheard of")]
                .map(|(start_seconds, scene)| PlannedScene {
                    start_seconds,
                    scene: scene.to_owned(),
                })
                .to_vec(),
            ..Script::default()
        };
        let plan = script.plan(&[section(0.0), section(10.0), section(20.0)]);
        let names: Vec<Option<&str>> = plan
            .iter()
            .map(|scene| scene.map(|scene| SCENES[scene].name))
            .collect();
        assert_eq!(names, [Some("Marble"), Some("Lasers"), None]);
    }
}
