//! The Orrery scene's own parts, worked out once a frame here rather than
//! at every pixel and point: the camera (where it is, its axes, its lens),
//! the orbits (each one's radius and tilt), the moments of a build and a
//! landing, and the cover's average colour. The shaders are
//! `shaders/orrery.*` (`setup` reads these as `uOrrery*`); the lab
//! (`apps/tv/visuals-lab/orrery.ts`) works out the same, and both check
//! themselves against `fixtures/orrery-rig.json`.

use super::look::COVER_SIDE;

/// The gate's angle round the sun: the front, toward the camera.
const NOW: f32 = -std::f32::consts::FRAC_PI_2;
/// Seconds of the score's future the system holds at most.
const AHEAD: f32 = 6.0;
const SUN_R: f32 = 0.3;
/// The orbits' radii, kick to lead.
const RADII: [f32; 5] = [0.62, 0.85, 1.08, 1.32, 1.58];

/// What the rig is worked out from: the frame's music, as the shaders'
/// uniforms of the same names have it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize, serde::Serialize))]
pub struct Input {
    /// `uBeats`, `uBeatSeconds`, `uSection`, `uSeed`, `uSceneTime`.
    pub beats: f32,
    pub beat_seconds: f32,
    pub section: f32,
    pub seed: f32,
    pub scene_time: f32,
    /// `uCueIn`, `uCueBuild`, `uCueSince`, `uCueLanded`, `uDrop`.
    pub cue_in: f32,
    pub cue_build: f32,
    pub cue_since: f32,
    pub cue_landed: f32,
    pub drop: f32,
    /// `uHit`, `uSnare`, `uBass`.
    pub hit: f32,
    pub snare: f32,
    pub bass: f32,
}

/// The rig, as the shaders read it: each a `vec4` uniform.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(test, derive(serde::Deserialize, serde::Serialize))]
pub struct Rig {
    /// `uOrreryEye`: where the camera is, and its lens (screen heights).
    pub eye: [f32; 4],
    /// `uOrreryRight`, `uOrreryUp`, `uOrreryForward`: its axes; and the
    /// system's scale, the beats round an orbit, the way the orbits turn.
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    /// `uOrreryOrbits`: each orbit's radius, the sine and cosine of its
    /// tilt about the gate's line, and the tilt.
    pub orbits: [[f32; 4]; 5],
    /// `uOrreryMoment`: the lit orbit, the last bar's tightening, the
    /// landing's punch, the shell of light after it.
    pub moment: [f32; 4],
    /// `uOrreryMore`: the shell's radius, the sun's, the seconds of score
    /// the orbits hold, how far the build has wound up.
    pub more: [f32; 4],
    /// `uOrreryBuild`: the build's riser, a hit on each beat, then each
    /// half beat in the last bar, then each quarter in the last beat, full
    /// on the hit's own frame; and how many a beat it is hitting.
    pub build: [f32; 4],
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// GLSL's `sign`.
fn sign(x: f32) -> f32 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// `hash12` in helpers.glsl.
fn hash12([x, y]: [f32; 2]) -> f32 {
    let mut p = [fract(x * 0.1031), fract(y * 0.1031), fract(x * 0.1031)];
    let d = p[0] * (p[1] + 33.33) + p[1] * (p[2] + 33.33) + p[2] * (p[0] + 33.33);
    p = p.map(|v| v + d);
    fract((p[0] + p[1]) * p[2])
}

fn normalize([x, y, z]: [f32; 3]) -> [f32; 3] {
    let length = (x * x + y * y + z * z).sqrt().max(1e-6);
    [x / length, y / length, z / length]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

const UP: [f32; 3] = [0.0, 1.0, 0.0];

impl Rig {
    pub fn new(input: &Input) -> Self {
        let beat = input.beat_seconds.max(0.2);
        let cued = if input.cue_in <= 98.0 { 1.0 } else { 0.0 };
        let landed = input.drop.max(smoothstep(0.0, 0.15, input.cue_landed));
        let since = (input.cue_since / (8.0 * beat)).clamp(0.0, 1.0);
        // The landing's blow: full on its own frame, mostly gone in a beat.
        let punch = if input.cue_since <= 30.0 {
            landed * (-(input.cue_since.max(0.0) / beat) * 1.4).exp()
        } else {
            0.0
        };
        let nova = if input.cue_since >= 0.0 {
            landed * (1.0 - since)
        } else {
            0.0
        };
        let after = landed * smoothstep(16.0, 10.0, input.cue_since / beat);
        let tight = cued * smoothstep(4.0 * beat, 0.0, input.cue_in);
        let last = cued * smoothstep(2.0 * beat, 0.15 * beat, input.cue_in);
        let w = (cued * input.cue_build.clamp(0.0, 1.0)).max(tight);

        // The block of eight bars, a new one cutting in on its downbeat.
        let block = ((input.beats / 4.0).floor() / 8.0).floor();
        let h = hash12([input.section * 7.31 + 1.7, block * 3.17 + 0.5 + input.seed]);
        let k = hash12([block * 5.9 + 2.3, input.section * 1.3 + input.seed * 11.0]);
        let side_of_block = 1.5 * (h - 0.5);
        let height = 0.3 + 0.42 * k;
        let distance = 2.35 + 0.75 * fract(h * 7.7);
        let lit = (fract(k * 5.3) * 5.0).floor();

        let turn = if hash12([input.seed * 13.1, 4.2]) < 0.5 {
            1.0
        } else {
            -1.0
        };
        let look = 8.0 - 4.0 * w - 1.5 * tight - 1.0 * last;
        let scale = (1.0 - 0.3 * w - 0.15 * tight - 0.4 * last)
            * (1.0 + 0.7 * punch + 0.15 * after)
            * (1.0 + 0.12 * input.hit);

        // The camera: a slow drift round the system, the block's place, a
        // nod on every beat, and the build and the landing.
        let beat_phase = fract(input.beats);
        let nod = (1.0 - beat_phase) * (1.0 - beat_phase);
        // Each beat steps the camera round the system, fastest on the
        // beat's own frame and settled a fifth of a beat on.
        let step = 0.07 * turn * (input.beats.floor() + 1.0 - (-beat_phase * 14.0).exp());
        let sway = 0.22 * (input.scene_time * 0.13 + input.seed * 6.0).sin()
            + 0.02 * input.scene_time
            + step * (1.0 - last)
            + 0.6 * last * sign(side_of_block + 1e-3);
        let side = side_of_block + sway;
        let azimuth = NOW + side + 0.45 * w * sign(side + 1e-3);
        let elevation = height
            + (0.08 - height) * w.sqrt()
            + 0.55 * punch
            + 0.2 * after
            + 0.06 * input.hit
            + 0.04 * input.bass
            + 0.025 * nod;
        let dist = distance
            * (1.0 - 0.25 * w - 0.1 * tight - 0.4 * last)
            * (1.0 - 0.18 * punch)
            * (1.0 - 0.1 * input.hit)
            * (1.0 - 0.06 * input.snare);
        let pos = [
            azimuth.cos() * elevation.cos() * dist,
            elevation.sin() * dist,
            azimuth.sin() * elevation.cos() * dist,
        ];
        let fw0 = normalize(pos.map(|v| -v));
        let rt0 = normalize(cross(fw0, UP));
        // The sun sits a little right of the middle, the system below the
        // eye, until the last beats close on it.
        let target = [
            -rt0[0] * 0.3 * dist / 2.6 * (1.0 - last),
            -0.08 * (1.0 - last),
            -rt0[2] * 0.3 * dist / 2.6 * (1.0 - last),
        ];
        let fw = normalize([target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]]);
        let rt = normalize(cross(fw, UP));
        let up = cross(rt, fw);
        // The last beats before a landing roll the camera over.
        let roll = 0.6 * last * sign(side_of_block + 1e-3);
        let (s, c) = roll.sin_cos();
        let right = [0, 1, 2].map(|i| rt[i] * c + up[i] * s);
        let up = [0, 1, 2].map(|i| up[i] * c - rt[i] * s);
        let lens = 1.2 * (1.0 + 0.15 * w + 0.5 * last) * (1.0 - 0.22 * punch);

        // The orbits: tilted about the gate's line, fanned a little in a
        // groove, laid flat by a build, flung open by the landing, twisted
        // by the snare.
        let fan = (0.06 + 0.1 * fract(side_of_block * 3.7 + 0.5)) * (1.0 - w);
        let open = 0.6 * punch + 0.2 * after;
        let orbits = std::array::from_fn(|i| {
            let k = (i + 1) as f32;
            let alt = if i % 2 == 0 { 1.0 } else { -1.0 };
            let twist = if i == 1 { 0.3 } else { 0.12 };
            let tilt = if i == 3 {
                0.0
            } else {
                alt * (fan * 0.6 * k + open * (0.35 + 0.22 * k) + input.snare * twist)
            };
            [RADII[i] * scale, tilt.sin(), tilt.cos(), tilt]
        });

        let sun =
            SUN_R * scale / (1.0 + 0.5 * punch) * (1.0 + 0.16 * input.hit + 0.03 * input.bass);
        let shell = SUN_R + since * 3.6 * scale;
        let reach = AHEAD.min(look * beat);
        // The riser: faster as the landing nears, each hit full on its
        // own frame and gone before the next.
        let beats_left = input.cue_in / beat;
        let rate = if beats_left > 4.0 {
            1.0
        } else if beats_left > 1.0 {
            2.0
        } else {
            4.0
        };
        let decay = 1.0 - fract(input.beats * rate);
        let riser = w * (1.0 - last * 0.4) * decay * decay * decay;
        Self {
            eye: [pos[0], pos[1], pos[2], lens],
            right: [right[0], right[1], right[2], scale],
            up: [up[0], up[1], up[2], look],
            forward: [fw[0], fw[1], fw[2], turn],
            orbits,
            moment: [lit, tight, punch, nova],
            more: [shell, sun, reach, w],
            build: [riser, rate, 0.0, 0.0],
        }
    }
}

/// The cover's average colour (`uOrreryCover`'s rgb), from nine of its
/// pixels on a grid, and the chrome the scene lights its neutral parts
/// in (its alpha): the grey as light as the palette's hot colour at full
/// strength.
pub fn cover_light(rgba: &[u8], hot: [f32; 3]) -> [f32; 4] {
    let side = COVER_SIDE;
    let peak = hot[0].max(hot[1]).max(hot[2]).max(1e-3);
    let chrome = (0.3 * hot[0] + 0.55 * hot[1] + 0.15 * hot[2]) / peak;
    if rgba.len() < side * side * 4 {
        return [0.3, 0.3, 0.3, chrome];
    }
    let mut sum = [0.0; 3];
    for i in 0..3 {
        for j in 0..3 {
            let x = ((0.17 + 0.33 * i as f32) * side as f32) as usize;
            let y = ((0.17 + 0.33 * j as f32) * side as f32) as usize;
            let at = (y.min(side - 1) * side + x.min(side - 1)) * 4;
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += f32::from(rgba[at + channel]) / 255.0;
            }
        }
    }
    [sum[0] / 9.0, sum[1] / 9.0, sum[2] / 9.0, chrome]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize, serde::Serialize)]
    struct Case {
        input: Input,
        rig: Rig,
    }

    fn inputs() -> Vec<Input> {
        let groove = Input {
            beats: 151.43,
            beat_seconds: 0.496,
            section: 2.0,
            seed: 0.37,
            scene_time: 12.5,
            cue_in: 99.0,
            cue_build: 0.0,
            cue_since: 40.0,
            cue_landed: 0.0,
            drop: 0.0,
            hit: 0.6,
            snare: 0.2,
            bass: 0.5,
        };
        vec![
            groove,
            // The last beat before a landing.
            Input {
                cue_in: 0.4,
                cue_build: 0.9,
                ..groove
            },
            // The landing's own frame, and a beat on.
            Input {
                cue_since: 0.0,
                cue_landed: 1.0,
                drop: 0.98,
                ..groove
            },
            Input {
                beats: 32.5,
                cue_since: 0.5,
                cue_landed: 1.0,
                drop: 0.9,
                seed: 0.81,
                section: 0.0,
                ..groove
            },
        ]
    }

    /// The lab's `orrery.ts` reads the same file (`orrery.test.ts`), so
    /// the two stay in step. `ORRERY_FIXTURE=write` writes it afresh.
    #[test]
    fn the_rig_matches_the_fixture_the_lab_checks_too() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/visuals/fixtures/orrery-rig.json"
        );
        let cases: Vec<Case> = inputs()
            .into_iter()
            .map(|input| Case {
                rig: Rig::new(&input),
                input,
            })
            .collect();
        if std::env::var("ORRERY_FIXTURE").as_deref() == Ok("write") {
            std::fs::write(path, serde_json::to_string_pretty(&cases).unwrap()).unwrap();
        }
        let fixture: Vec<Case> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(fixture.len(), cases.len());
        for (want, got) in fixture.iter().zip(&cases) {
            assert_eq!(want.input, got.input);
            let pairs = [
                (want.rig.eye, got.rig.eye),
                (want.rig.right, got.rig.right),
                (want.rig.up, got.rig.up),
                (want.rig.forward, got.rig.forward),
                (want.rig.moment, got.rig.moment),
                (want.rig.more, got.rig.more),
                (want.rig.build, got.rig.build),
            ]
            .into_iter()
            .chain(want.rig.orbits.into_iter().zip(got.rig.orbits));
            for (a, b) in pairs {
                for (x, y) in a.iter().zip(b) {
                    assert!((x - y).abs() < 1e-4, "{a:?} vs {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_landing_hits_on_its_own_frame() {
        let [_, _, landing, _] = inputs()[..] else {
            panic!()
        };
        let at = |since: f32| {
            Rig::new(&Input {
                cue_since: since,
                ..landing
            })
        };
        // The punch and the camera's throw are greatest on the frame the
        // landing comes, not frames after.
        let rise = |rig: &Rig| {
            let [x, y, z, _] = rig.eye;
            y / (x * x + y * y + z * z).sqrt()
        };
        let on = at(0.0);
        let next = at(1.0 / 60.0);
        assert!(on.moment[2] > next.moment[2]);
        assert!(on.right[3] > next.right[3]);
        assert!(rise(&on) > rise(&next));
        // And the frame before it, still the build's, is nothing like it.
        let before = Rig::new(&Input {
            cue_in: 1.0 / 60.0,
            cue_since: 40.0,
            cue_landed: 0.0,
            drop: 0.0,
            cue_build: 1.0,
            ..landing
        });
        assert!(
            rise(&on) > rise(&before) + 0.2,
            "{:?} {:?}",
            on.eye,
            before.eye
        );
    }

    #[test]
    fn the_riser_hits_on_its_own_frames() {
        let [_, building, ..] = inputs()[..] else {
            panic!()
        };
        // Seconds to go and the subdivision it hits on then.
        for (left, rate) in [(6.0, 1.0), (2.0, 2.0), (0.3, 4.0)] {
            let at = |beats: f32| {
                Rig::new(&Input {
                    beats,
                    cue_in: left * building.beat_seconds,
                    cue_build: 0.8,
                    ..building
                })
                .build
            };
            let hit = 40.0 + 1.0 / rate;
            let [on, got_rate, ..] = at(hit);
            let after = at(hit + building.beat_seconds.recip() / 60.0)[0];
            let before = at(hit - building.beat_seconds.recip() / 60.0)[0];
            assert_eq!(got_rate, rate);
            assert!(
                on > 0.4 && on > after && on > 3.0 * before,
                "{on} {after} {before}"
            );
        }
    }

    #[test]
    fn the_axes_are_square_to_each_other() {
        for input in inputs() {
            let rig = Rig::new(&input);
            let [r, u, f] = [rig.right, rig.up, rig.forward].map(|v| [v[0], v[1], v[2]]);
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            assert!(dot(r, u).abs() < 1e-4 && dot(r, f).abs() < 1e-4 && dot(u, f).abs() < 1e-4);
            assert!((dot(f, f) - 1.0).abs() < 1e-4);
        }
    }
}
