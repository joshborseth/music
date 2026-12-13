//! How close the visuals' moments land to the music's own hits: every
//! change of scene, every landing (the flash and punch of a build's drop,
//! or of the music coming back after a breath), and every section start in
//! a real song, each against the hits heard in its samples.
//!
//! The song plays through the visuals' own `Listener` and `Director`, as
//! `music-film` plays it (frame `k` is the song at `k / 60` seconds), and
//! each moment is placed at the song time its frame shows: for a change,
//! the first frame where its transition visibly hits (`transition::impact`).
//! The hits come from the samples alone, not the server's analysis: a
//! spectral flux a millisecond and a half apart (`Onsets`), its peaks the
//! hits, each as strong as its peak.
//!
//! Each hit is weighed by how far it stands out from the second around it
//! (a stab, an impact, a part's first hit far; the steady kick and
//! off-beat of a groove a little). For each moment it reports the nearest
//! hit (within `NEAR`), and its shot: the hit under it, unless a hit within
//! a sixteenth (`reach`) stands out twice as far, as the server picks them
//! (`apps/server/src/analysis/shots.ts`); and, as a hint that the beat
//! grid itself may be off, any hit within half a beat that stands out
//! twice as far again. Errors are in milliseconds and in beats.
//!
//! ```sh
//! VISUALS_SONG_PCM=song.f32 VISUALS_SONG_ANALYSIS=analysis.json \
//!   VISUALS_SYNC_OUT=sync.json cargo test -p music-tv visuals::sync -- --ignored --nocapture
//! ```
//!
//! The samples are mono 44.1 kHz floats (`ffmpeg -i song.m4a -ac 1 -ar
//! 44100 -f f32le song.f32`), the analysis what `/tv/analysis` serves.

use serde_json::{Value, json};

use super::cues::FAR;
use super::director::{Director, Reason};
use super::music::{Listener, Song};
use super::transition;
use crate::audio::scope::SCOPE;
use crate::catalog::{Analysis, Score, TransitionKind};
use crate::visualizer::fft;

const RATE: u32 = 44_100;
const FPS: f64 = 60.0;
/// The flux's window and hop, in samples: 11.6 ms and 1.45 ms.
const WINDOW: usize = 512;
const HOP: usize = 64;
/// The flux is each bin's rise over this many hops.
const LAG: usize = 2;
/// The highest frequency the flux reads.
const TOP_HZ: f64 = 11_025.0;
/// How long before a hit its flux peaks, in seconds.
const FLUX_LEAD: f64 = 0.0028;
/// A peak is the highest point this many seconds each side.
const PEAK_SPAN: f64 = 0.025;
/// The nearest hit counts within this many seconds.
const NEAR: f64 = 0.06;
/// A peak is a hit when it stands this far out from the second around it,
/// in standard deviations: ripples on a held note aren't hits.
const HIT_STANDOUT: f32 = 1.0;
/// A hit is a shot (a stab, an impact, a crash, the first hit of a new
/// part) when it stands this far out: as the server's accents do.
const SHOT_STANDOUT: f32 = 2.5;
/** How much farther out a shot off the grid must stand than the hit on it. */
const OFF_GRID: f32 = 2.0;
/// The hit under a moment is looked for this many seconds each side.
const UNDER: f64 = 0.035;

/// A hit heard in the samples: when it starts, and how hard.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub at: f64,
    pub strength: f32,
    /// How far it stands out from the second around it.
    pub standout: f32,
}

/// The song's hits, from a spectral flux of its samples.
pub struct Onsets {
    pub hits: Vec<Hit>,
}

impl Onsets {
    pub fn new(samples: &[f32], rate: u32) -> Self {
        let window: Vec<f32> = (0..WINDOW)
            .map(|i| {
                0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (WINDOW - 1) as f32).cos()
            })
            .collect();
        let frames = samples.len() / HOP;
        // Up to 11 kHz, as the server hears a song (at 22.05 kHz): a hi-hat's
        // air above that would make a flam's second hit the bigger.
        let bins = (WINDOW as f64 * TOP_HZ / f64::from(rate)) as usize;
        let mut real = vec![0.0f32; WINDOW];
        let mut imaginary = vec![0.0f32; WINDOW];
        let mut history: Vec<Vec<f32>> = vec![vec![0.0; WINDOW / 2]; LAG + 1];
        let mut flux = vec![0.0f32; frames];
        for (frame, out) in flux.iter_mut().enumerate() {
            // Centred on the frame's own sample.
            let start = (frame * HOP) as isize - WINDOW as isize / 2;
            for i in 0..WINDOW {
                let at = start + i as isize;
                real[i] = if at >= 0 && (at as usize) < samples.len() {
                    samples[at as usize] * window[i]
                } else {
                    0.0
                };
                imaginary[i] = 0.0;
            }
            fft(&mut real, &mut imaginary);
            let mut now = std::mem::take(&mut history[frame % (LAG + 1)]);
            for bin in 1..bins {
                let magnitude = (real[bin] * real[bin] + imaginary[bin] * imaginary[bin]).sqrt();
                now[bin] = (1.0 + 100.0 * magnitude).ln();
            }
            let before = &history[(frame + 1) % (LAG + 1)];
            if frame >= LAG {
                *out = (1..bins)
                    .map(|bin| (now[bin] - before[bin]).max(0.0))
                    .sum::<f32>()
                    / bins as f32;
            }
            history[frame % (LAG + 1)] = now;
        }
        let rate = f64::from(rate) / HOP as f64;
        // The flux of a hit peaks while the hit is still in the window's
        // leading half: 2.8 ms before it (measured on clicks,
        // `hits_are_timed_to_a_couple_of_ms`).
        let bias = -FLUX_LEAD;
        let span = (PEAK_SPAN * rate).round() as usize;
        let mut hits = Vec::new();
        for frame in span..flux.len().saturating_sub(span) {
            let value = flux[frame];
            if value <= 0.0 {
                continue;
            }
            let highest = flux[frame - span..=frame + span]
                .iter()
                .enumerate()
                .all(|(i, other)| *other < value || (*other == value && i >= span));
            if highest {
                hits.push(Hit {
                    at: frame as f64 / rate - bias,
                    strength: value,
                    standout: 0.0,
                });
            }
        }
        // How far each stands out from the second around it, in standard
        // deviations of the flux there: a stab or a crash stands out, the
        // kick and hat of a steady groove much less, a ripple not at all.
        let reach = rate as usize;
        let mut sums = vec![0.0f64; flux.len() + 1];
        let mut squares = vec![0.0f64; flux.len() + 1];
        for (i, value) in flux.iter().enumerate() {
            sums[i + 1] = sums[i] + f64::from(*value);
            squares[i + 1] = squares[i] + f64::from(*value).powi(2);
        }
        for hit in &mut hits {
            let frame = ((hit.at + FLUX_LEAD) * rate).round().max(0.0) as usize;
            let from = frame.saturating_sub(reach);
            let to = (frame + reach + 1).min(flux.len());
            let n = (to - from).max(1) as f64;
            let mean = (sums[to] - sums[from]) / n;
            let deviation = ((squares[to] - squares[from]) / n - mean * mean)
                .max(1e-12)
                .sqrt();
            hit.standout = ((f64::from(hit.strength) - mean) / deviation) as f32;
        }
        hits.retain(|hit| hit.standout >= HIT_STANDOUT);
        Self { hits }
    }

    /// The hit nearest `t`, within `reach` seconds.
    pub fn nearest(&self, t: f64, reach: f64) -> Option<Hit> {
        self.within(t, reach)
            .min_by(|a, b| (a.at - t).abs().total_cmp(&(b.at - t).abs()))
    }

    /// The hit that stands out most within `reach` seconds of `t`.
    pub fn most_striking(&self, t: f64, reach: f64) -> Option<Hit> {
        self.within(t, reach)
            .max_by(|a, b| a.standout.total_cmp(&b.standout))
    }

    /// The shot for a moment at `t`: the hit under it (the most striking
    /// within `UNDER`), unless a hit within `reach` seconds stands out as a
    /// shot at least `OFF_GRID` times as far (a nearer one winning over one
    /// a little more striking farther off); or the nearest hit.
    pub fn shot(&self, t: f64, reach: f64) -> Option<Hit> {
        let on_grid = self.most_striking(t, UNDER);
        let score = |hit: &Hit| {
            let off = (hit.at - t) / reach;
            hit.standout * (1.0 - 0.3 * (off * off) as f32)
        };
        let off_grid = self
            .within(t, reach)
            .filter(|hit| hit.standout >= SHOT_STANDOUT)
            .max_by(|a, b| score(a).total_cmp(&score(b)))
            .filter(|hit| score(hit) >= OFF_GRID * on_grid.map_or(0.0, |hit| hit.standout));
        off_grid.or(on_grid).or_else(|| self.nearest(t, NEAR))
    }

    fn within(&self, t: f64, reach: f64) -> impl Iterator<Item = Hit> + '_ {
        let from = self.hits.partition_point(|hit| hit.at < t - reach);
        self.hits[from..]
            .iter()
            .take_while(move |hit| hit.at <= t + reach)
            .copied()
    }
}

/// Seconds each side of a moment its shot is looked for: a sixteenth,
/// within limits: near enough to be the same moment, never the next eighth.
fn reach(beat_seconds: f64) -> f64 {
    (0.25 * beat_seconds).clamp(0.06, 0.15)
}

/// A moment the screen shows.
#[derive(Debug, Clone)]
pub struct Moment {
    /// "change", "landing", or "section".
    pub what: &'static str,
    /// Why, or how.
    pub detail: String,
    pub frame: u64,
    /// The song time the frame shows.
    pub at: f64,
    pub beat_seconds: f64,
}

/// Play the song through the listener and the director, frame by frame,
/// and list its moments.
pub fn moments(analysis: &Analysis, samples: &[f32]) -> Vec<Moment> {
    SCOPE.set_rate(RATE);
    let mut listener = Listener::new();
    listener.new_song();
    // As `music-film` draws a film: frame `k` is the song at `k / 60`.
    listener.jump_show_ahead(0.0);
    let mut director = Director::new(0x5eed);
    let dt = 1.0 / FPS;
    let duration = samples.len() as f64 / f64::from(RATE);
    let mut written = 0;
    let mut moments = Vec::new();
    // A change waits for the frame its transition hits on.
    let mut waiting: Option<(TransitionKind, Reason, f32)> = None;
    let mut last_since = FAR;
    let mut last_section = None;
    let mut frame = 0u64;
    loop {
        let t = frame as f64 * dt;
        if t >= duration {
            break;
        }
        let until = ((t * f64::from(RATE)) as usize).min(samples.len());
        if until > written {
            SCOPE.write(&samples[written..until], 1);
            written = until;
        }
        let music = listener.hear(
            dt as f32,
            Some(Song {
                analysis,
                seconds: t,
                playing: true,
            }),
        );
        let shot = director.direct(&music, Some("song"));
        let at = listener.song_seconds();
        let beat_seconds = f64::from(music.beat_seconds);
        let mut push = |what: &'static str, detail: String| {
            moments.push(Moment {
                what,
                detail,
                frame,
                at,
                beat_seconds,
            });
        };
        if let Some(change) = director.take_change()
            && change.reason != Reason::NewSong
        {
            waiting = Some((change.kind, change.reason, transition::impact(change.kind)));
        }
        if let Some((kind, reason, impact)) = waiting {
            let progress = shot.next.map_or(1.0, |(_, progress)| progress);
            if kind == TransitionKind::Cut || progress >= impact {
                push("change", format!("{} {kind:?}", reason.label()));
                waiting = None;
            }
        }
        let cue = music.parts.cue;
        if (cue.since < last_since && cue.since < 0.1) || music.drop_landed {
            push(
                "landing",
                if music.drop_landed {
                    "drop".to_owned()
                } else {
                    "cue".to_owned()
                },
            );
        }
        last_since = cue.since;
        let section = music.section.map(|section| section.index);
        if section.is_some() && last_section.is_some() && section > last_section {
            push(
                "section",
                format!("{:?}", music.section.map(|section| section.kind)),
            );
        }
        last_section = section;
        frame += 1;
    }
    moments
}

/// One moment against the hits.
fn measure(moment: &Moment, onsets: &Onsets) -> Value {
    let reach = reach(moment.beat_seconds);
    let near = onsets.nearest(moment.at, NEAR);
    let strongest = onsets.shot(moment.at, reach);
    // The most striking hit within half a beat, when it stands out twice
    // as far as the shot: a bigger hit an eighth off says the grid may be.
    let big = onsets
        .most_striking(moment.at, 0.5 * moment.beat_seconds)
        .filter(|big| {
            strongest.is_none_or(|shot| big.standout >= OFF_GRID * shot.standout.max(1.0))
        });
    let ms = |hit: Option<Hit>| hit.map(|hit| ((moment.at - hit.at) * 1000.0).round());
    json!({
        "what": moment.what,
        "detail": moment.detail,
        "frame": moment.frame,
        "at": moment.at,
        "nearMs": ms(near),
        "shotMs": ms(strongest),
        "shotBeats": strongest.map(|hit| (moment.at - hit.at) / moment.beat_seconds),
        "shotStandout": strongest.map(|hit| hit.standout),
        "bigBeats": big.map(|hit| (moment.at - hit.at) / moment.beat_seconds),
    })
}

fn percentile(values: &mut [f64], share: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * share).round() as usize]
}

/// The moments of one kind, summed up: how many, the median and 90th
/// percentile of how far off their shot they are, and how many within a
/// frame of it.
fn summary(rows: &[Value], what: &str) -> Value {
    let rows: Vec<&Value> = rows.iter().filter(|row| row["what"] == what).collect();
    let mut shot: Vec<f64> = rows
        .iter()
        .filter_map(|row| row["shotMs"].as_f64())
        .map(f64::abs)
        .collect();
    let mut near: Vec<f64> = rows
        .iter()
        .filter_map(|row| row["nearMs"].as_f64())
        .map(f64::abs)
        .collect();
    let mut beats: Vec<f64> = rows
        .iter()
        .filter_map(|row| row["shotBeats"].as_f64())
        .map(f64::abs)
        .collect();
    let within = shot.iter().filter(|ms| **ms <= 1000.0 / FPS).count();
    let off_beat = beats.iter().filter(|beats| **beats >= 0.25).count();
    let bigger_off_grid = rows
        .iter()
        .filter_map(|row| row["bigBeats"].as_f64())
        .filter(|beats| beats.abs() >= 0.25)
        .count();
    json!({
        "count": rows.len(),
        "noHitNear": rows.len() - near.len(),
        "nearMedianMs": percentile(&mut near, 0.5),
        "shotMedianMs": percentile(&mut shot, 0.5),
        "shotP90Ms": percentile(&mut shot, 0.9),
        "shotMaxMs": percentile(&mut shot, 1.0),
        "shotMedianBeats": percentile(&mut beats, 0.5),
        "withinFrame": within,
        "quarterBeatOrMoreOff": off_beat,
        "biggerHitOffGrid": bigger_off_grid,
    })
}

#[test]
fn hits_are_timed_to_a_couple_of_ms() {
    // Clicks (a short burst of decaying noise) at known times over a
    // quiet hum.
    let rate = RATE;
    let mut samples: Vec<f32> = (0..rate as usize * 4)
        .map(|i| 0.01 * (i as f32 * 0.05).sin())
        .collect();
    let times = [0.5, 1.234, 2.0071, 3.3];
    let mut seed = 1u32;
    for t in times {
        let start = (t * f64::from(rate)) as usize;
        for i in 0..400 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
            samples[start + i] += noise * (-(i as f32) / 80.0).exp();
        }
    }
    let onsets = Onsets::new(&samples, rate);
    for t in times {
        let hit = onsets.nearest(t, 0.05).expect("a hit");
        assert!((hit.at - t).abs() < 0.002, "{t}: {hit:?}");
    }
}

#[test]
#[ignore = "needs a song: see the module's docs"]
fn measure_a_song() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let pcm = std::fs::read(var("VISUALS_SONG_PCM")).expect("the song's samples");
    let samples: Vec<f32> = pcm
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    let mut analysis: Analysis =
        serde_json::from_slice(&std::fs::read(var("VISUALS_SONG_ANALYSIS")).expect("analysis"))
            .expect("an analysis");
    analysis.score = analysis
        .score_image
        .take()
        .and_then(|image| Score::decode(&image));
    let onsets = Onsets::new(&samples, RATE);
    let moments = moments(&analysis, &samples);
    let rows: Vec<Value> = moments
        .iter()
        .map(|moment| measure(moment, &onsets))
        .collect();
    for row in &rows {
        println!(
            "{:>8.3} s  {:<8} {:<32} near {:>5} ms  shot {:>5} ms {:>6.2} beats",
            row["at"].as_f64().unwrap_or(0.0),
            row["what"].as_str().unwrap_or(""),
            row["detail"].as_str().unwrap_or(""),
            row["nearMs"]
                .as_f64()
                .map_or("-".to_owned(), |ms| ms.to_string()),
            row["shotMs"]
                .as_f64()
                .map_or("-".to_owned(), |ms| ms.to_string()),
            row["shotBeats"].as_f64().unwrap_or(f64::NAN),
        );
    }
    let summaries = json!({
        "change": summary(&rows, "change"),
        "landing": summary(&rows, "landing"),
        "section": summary(&rows, "section"),
    });
    println!("{summaries:#}");
    if let Ok(out) = std::env::var("VISUALS_SYNC_OUT") {
        let out_json = json!({
            "videoId": analysis.video_id,
            "tempo": analysis.tempo,
            "summary": summaries,
            "moments": rows,
        });
        std::fs::write(out, out_json.to_string()).expect("written");
    }
}
