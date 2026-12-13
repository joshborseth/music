//! SWARM: the particle engine (`particles.rs`) as a scene, in 3D. A flock
//! of particles (32 768 on the TV, 262 144 in a film) flies through space
//! in the cover's colors, forming shapes the music drives, seen by a camera
//! that moves through them. The shapes are `shaders/swarm_targets.glsl`;
//! the sky and the trails under the particles are `shaders/swarm.glsl`;
//! the points, projected, fogged, and sized by depth, `particles.vert`.
//!
//! [`Choreography`] decides, once a frame, what the swarm does: which
//! shape it holds and which comes next, how far along the change is, the
//! camera (each shape has its own vantage, which the camera flies to with
//! it), the kick's push of the camera and blast of the flock, the snare's
//! twist, the build's squeeze and spin, the stream behind the lead melody,
//! and the landing, which throws the flock into a shockwave round the
//! camera's view (rings swelling past the frame's edges, debris flying
//! past the lens, the sky turned to warp), with the lens punched wide,
//! until the fourth beat after, when the particles snap into the next
//! shape. It works only from the music's values, so the lab
//! (`apps/tv/visuals-lab/particles.ts`, `choreography`) makes the same
//! moves from the same frames; keep the two in step.

use super::gpu::{Gl, Program, Target, set_f32, set_vec4};
use super::music::Music;
use super::particles::{self, Forces, Particles, Prepare};

/// The shapes, in `swarm_targets.glsl`'s numbering: a ribbon of birds, a
/// tunnel of rings, the cover in relief (where the swarm starts), and the
/// score as a landscape.
const RIBBON: u32 = 0;
const TUNNEL: u32 = 1;
const COVER: u32 = 2;
const TERRAIN: u32 = 3;
const SHAPES: u32 = 4;

/// Bars a shape holds before the next phrase brings another.
const PHRASE_BARS: i64 = 8;
/// Seconds a change of shape takes to sweep through the swarm when there
/// is no beat to land it on. On a downbeat, or the snap back after a drop,
/// it takes none: the change hits on the beat's own frame.
const MORPH_SECONDS: f32 = 1.2;
/// How far a hit moves every particle toward its new place on the hit's
/// own frame (the stream's flag, `particles_update.glsl`): a change of
/// shape, and a snare's twist. The spring finishes the rest.
const CHANGE_JUMP: f32 = 0.9;
const SNARE_JUMP: f32 = 0.35;
/// How much of the way to the new vantage the camera cuts on a change's
/// own frame, and how fast it settles the rest (a second).
const CAMERA_JUMP: f32 = 0.65;
const CAMERA_SETTLE: f32 = 9.0;
/// Without a beat to count, seconds a shape holds.
const NO_BEAT_SECONDS: f32 = 20.0;
/// Seconds without a new bar after which there is no beat to count.
const NO_BEAT_BARS_SECONDS: f32 = 4.0;
/// The kick envelope must jump this much in a frame to be a new hit; the
/// snare's likewise.
const KICK_RISE: f32 = 0.2;
const SNARE_RISE: f32 = 0.3;
/// The drop envelope jumps this much the frame a drop lands.
const DROP_RISE: f32 = 0.3;
/// A landing of the choreography this big blows the flock apart too.
/// How far ahead of the camera a landing's shockwave starts.
const BURST_AHEAD: f32 = 1.7;
const BIG_LANDING: f32 = 0.3;
/// Beats a drop holds the swarm blown apart, at the least: it snaps back
/// on the first beat after (the fourth beat after the drop's).
const APART_BEATS: f32 = 3.5;
/// Without a beat to count, seconds a drop holds it apart.
const APART_SECONDS: f32 = 1.2;
/// The longest step the simulation takes; a longer frame is cut to it.
const LONGEST_STEP: f32 = 1.0 / 20.0;
/// How far each snare turns the shape, in radians.
const SNARE_TWIST: f32 = 0.42;

/// The camera: where it is and how wide it sees (`uSwarmEye`: x, y, z,
/// and the focal length, centered units across a unit of depth), and which
/// way it faces (`uSwarmRight`, `uSwarmUp`, `uSwarmForward`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
}

/// What the swarm does this frame: its uniforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cues {
    /// The shape before and after, how far each particle has moved on,
    /// and, while a drop holds the shape apart, 1 and the seconds since
    /// it landed; otherwise minus the seconds since the shape last changed
    /// (0 on the change's own frame, which flashes) (`uSwarmForm`).
    pub form: [f32; 4],
    pub forces: Forces,
    /// The shape's own moves (`uSwarmMove`): the snares' twist (radians),
    /// which of two colors leads (0 to 1, swapped on each snare), how far
    /// a build squeezes it (0 to 1), and its spin (radians).
    pub moves: [f32; 4],
    pub camera: Camera,
    /// How much of the last frame's light stays (`uSwarmTrail`).
    pub trail: f32,
}

/// A shape's vantage: where the camera is, what it looks at, its roll,
/// and its focal length.
#[derive(Debug, Clone, Copy)]
struct Rig {
    eye: [f32; 3],
    look: [f32; 3],
    roll: f32,
    focal: f32,
}

/// Where the camera sees `shape` from, `beats` into the song, `side` (±1)
/// and `vantage` (0 to 1) varying it from one showing to the next.
fn rig(shape: u32, beats: f32, side: f32, vantage: f32) -> Rig {
    use std::f32::consts::{PI, TAU};
    match shape {
        // The ribbon: from outside and above, a turn every sixteen bars,
        // nearer or farther with the vantage.
        RIBBON => {
            let yaw = side * (vantage * TAU + beats * TAU / 64.0);
            let distance = 4.3 + 1.2 * vantage + 0.6 * (beats * PI / 23.0).sin();
            let height = 1.9 + 0.9 * (beats * PI / 32.0 + vantage * 5.0).sin();
            Rig {
                eye: [yaw.sin() * distance, height, yaw.cos() * distance],
                look: [0.0, -0.3, 0.0],
                roll: 0.15 * (beats * PI / 16.0).sin(),
                focal: 0.8,
            }
        }
        // Inside the tunnel, looking down it, weaving.
        TUNNEL => {
            let sway = [
                0.35 * (beats * PI / 8.0).sin(),
                0.25 * (beats * PI / 12.0 + 1.0).sin(),
            ];
            Rig {
                eye: [sway[0], sway[1], 4.2],
                look: [
                    0.6 * side * (beats * PI / 16.0).sin(),
                    0.35 * (beats * PI / 20.0).sin(),
                    -6.0,
                ],
                roll: side * (0.35 * (beats * PI / 16.0).sin() + beats * TAU / 128.0),
                focal: 0.7,
            }
        }
        // Before the cover, swinging round it.
        COVER => {
            let yaw = side * 0.45 * (beats * PI / 32.0 + vantage * 6.0).sin();
            let pitch = 0.3 * (beats * PI / 24.0 + 1.0).sin();
            let distance = 3.5 + 0.3 * (beats * PI / 24.0).sin();
            Rig {
                eye: [
                    yaw.sin() * pitch.cos() * distance,
                    pitch.sin() * distance,
                    yaw.cos() * pitch.cos() * distance,
                ],
                look: [0.0, 0.0, 0.0],
                roll: 0.1 * side * (beats * PI / 16.0).sin(),
                focal: 0.95,
            }
        }
        // Low over the landscape, banking.
        _ => {
            debug_assert_eq!(shape, TERRAIN);
            let x = side * 1.4 * (beats * PI / 32.0 + vantage * 4.0).sin();
            Rig {
                eye: [x, 0.25 + 0.3 * (beats * PI / 16.0).sin().abs(), 4.6],
                look: [x * 0.4, -0.9, -6.0],
                roll: -x * 0.12,
                focal: 0.75,
            }
        }
    }
}

fn mix3(a: [f32; 3], b: [f32; 3], f: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
    ]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalized(a: [f32; 3]) -> [f32; 3] {
    let length = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / length, a[1] / length, a[2] / length]
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The swarm's moves through a song.
#[derive(Debug, Clone)]
pub struct Choreography {
    random: u32,
    from: u32,
    to: u32,
    /// The vantages of the shape before and after.
    from_vantage: f32,
    to_vantage: f32,
    /// When the latest change of shape began, and how long it takes.
    changed: f32,
    morph: f32,
    /// The bar counted last, and how many have passed on this shape.
    bar: Option<i64>,
    /// The beat counted last.
    beat: Option<i64>,
    bars_on: i64,
    /// When the bar count last moved.
    bar_changed: f32,
    section: Option<usize>,
    /// The section changed: the next downbeat brings a new shape.
    section_changed: bool,
    last_time: Option<f32>,
    last_kick: f32,
    last_snare: f32,
    last_drop: f32,
    last_since: f32,
    /// When a drop blew the shape apart; `None` once it has re-formed.
    scattered: Option<f32>,
    /// When the swarm last snapped back, and when the latest landing hit.
    reformed: f32,
    landed: f32,
    /// Where the camera last looked from and along, and the middle of the
    /// latest landing's shockwave: a little ahead of where the camera
    /// was, so the burst fills the picture.
    eye: [f32; 3],
    forward: [f32; 3],
    burst: [f32; 3],
    stream_clock: f32,
    /// The kick's push of the camera, the lunge into a landing, the
    /// snares counted and the twist following them, which color leads,
    /// and the spin.
    push: f32,
    lunge: f32,
    snares: u32,
    twist: f32,
    swap: f32,
    spin: f32,
}

impl Choreography {
    /// The moves for a look with `seed` (0 to 1): the same seed makes the
    /// same moves to the same music.
    pub fn new(seed: f32) -> Self {
        let random = ((seed.clamp(0.0, 1.0) * 16_777_215.0) as u32).wrapping_mul(2_654_435_761) | 1;
        Self {
            random,
            from: COVER,
            to: COVER,
            from_vantage: seed,
            to_vantage: seed,
            changed: 0.0,
            morph: MORPH_SECONDS,
            bar: None,
            beat: None,
            bars_on: 0,
            bar_changed: 0.0,
            section: None,
            section_changed: false,
            last_time: None,
            last_kick: 0.0,
            last_snare: 0.0,
            last_drop: 0.0,
            last_since: f32::INFINITY,
            scattered: None,
            reformed: f32::NEG_INFINITY,
            landed: f32::NEG_INFINITY,
            eye: [0.0, 0.0, 4.3],
            forward: [0.0, 0.0, -1.0],
            burst: [0.0; 3],
            stream_clock: seed * 40.0,
            push: 0.0,
            lunge: 0.0,
            snares: 0,
            twist: 0.0,
            swap: 0.0,
            spin: seed * 6.0,
        }
    }

    fn next_random(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random
    }

    /// Move on to another shape, never the one showing.
    fn change(&mut self, time: f32, morph: f32) {
        let step = 1 + self.next_random() % (SHAPES - 1);
        self.from = self.to;
        self.to = (self.to + step) % SHAPES;
        self.from_vantage = self.to_vantage;
        self.to_vantage = (self.next_random() >> 8) as f32 / 16_777_216.0;
        self.changed = time;
        self.morph = morph;
        self.bars_on = 0;
    }

    /// One frame of `music` (whose section is `section`, if known).
    pub fn step(&mut self, music: &Music, section: Option<usize>) -> Cues {
        let time = music.time;
        let dt = match self.last_time {
            Some(last) => (time - last).clamp(0.0, LONGEST_STEP),
            None => {
                self.changed = time;
                self.bar_changed = time;
                1.0 / 60.0
            }
        };
        self.last_time = Some(time);
        if section != self.section {
            if self.section.is_some() {
                self.section_changed = true;
            }
            self.section = section;
        }

        let bar = (music.beats / 4.0).floor() as i64;
        let downbeat = self.bar.is_some_and(|last| bar > last);
        if self.bar != Some(bar) {
            self.bar = Some(bar);
            self.bar_changed = time;
        }
        let beat = music.beats.floor() as i64;
        let new_beat = self.beat.is_some_and(|last| beat > last);
        self.beat = Some(beat);

        // The drop, or a big landing of the plan: blown apart now, back
        // together a beat or two later.
        let parts = &music.parts;
        let cue = &parts.cue;
        let planned = cue.since < self.last_since && cue.since < 0.1 && cue.landed >= BIG_LANDING;
        self.last_since = cue.since;
        let dropped = music.drop - self.last_drop > DROP_RISE || planned;
        self.last_drop = music.drop;
        let mut blast = 0.0;
        if dropped && self.scattered.is_none() {
            self.scattered = Some(time);
            self.landed = time;
            self.burst = [
                self.eye[0] + BURST_AHEAD * self.forward[0],
                self.eye[1] + BURST_AHEAD * self.forward[1],
                self.eye[2] + BURST_AHEAD * self.forward[2],
            ];
            blast += 16.0;
        }
        // Without a beat (none counted for a while), the clock stands in
        // for the downbeats.
        let beatless = time - self.bar_changed > NO_BEAT_BARS_SECONDS;
        if let Some(at) = self.scattered {
            // Apart a beat and a half at least, so the explosion shows,
            // then together again on the next beat.
            let apart = time - at;
            if (new_beat && apart >= music.beat_seconds * APART_BEATS)
                || (beatless && apart > APART_SECONDS)
            {
                self.scattered = None;
                self.reformed = time;
                self.section_changed = false;
                self.change(time, 0.0);
            }
        } else if downbeat {
            self.bars_on += 1;
            if self.bars_on >= PHRASE_BARS || self.section_changed {
                self.section_changed = false;
                self.change(time, 0.0);
            }
        } else if beatless && time - self.changed > NO_BEAT_SECONDS {
            self.change(time, MORPH_SECONDS);
        }

        // Each kick blows the flock outward and pushes the camera in.
        let rise = music.kick - self.last_kick;
        self.last_kick = music.kick;
        let mut kicked = 0.0;
        if rise > KICK_RISE {
            kicked = rise * (0.7 + 1.2 * music.energy);
            self.push = (self.push + rise).min(1.5);
        }
        self.push *= (-dt * 7.0).exp();
        // Each snare twists the shape a step, the other color leading, on
        // the snare's own frame: the camera tips and the particles jump
        // most of the way there at once.
        let snared = parts.snare - self.last_snare > SNARE_RISE;
        if snared {
            self.snares += 1;
        }
        self.last_snare = parts.snare;
        self.twist = self.snares as f32 * SNARE_TWIST;
        self.swap = (self.snares % 2) as f32;

        // A build tightens: the flock squeezes in and spins faster, the
        // camera creeps in and narrows; in its last beat it squeezes to a
        // small knot spinning fastest, the camera barely drawing back, and
        // the landing throws the camera back with the lens punched wide.
        let building = cue.until < super::cues::FAR;
        let tight = f32::max(music.tension, if building { cue.build } else { 0.0 });
        let tight = tight.powf(1.5);
        let rush = if building {
            (1.0 - cue.until / music.beat_seconds.max(0.1)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.lunge = f32::max(rush * rush, self.lunge * (-dt * 3.0).exp());
        let land = (-(time - self.landed).max(0.0) * 2.2).exp();
        self.spin += dt * (0.15 + 0.3 * music.energy + 2.2 * tight + 3.0 * rush);
        // The squeeze: a kick never blows the flock out against it, so the
        // shape only tightens into a landing.
        let squeeze = (0.9 * tight * (1.0 - rush) + 0.9 * rush).min(0.9);
        blast += kicked * (1.0 - squeeze);

        let scatter = if self.scattered.is_some() { 1.0 } else { 0.0 };
        let snap = (-(time - self.reformed).max(0.0) * 2.5).exp();
        let since_change = (time - self.changed).max(0.0);
        let morph = if self.morph > 0.0 {
            (since_change / self.morph).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // Apart, the update pass puts each particle on its place in the
        // burst (the stream's flag below); back together, a stiff, damped
        // spring snaps it into the new shape within a few frames.
        let pull = if scatter > 0.0 {
            30.0
        } else {
            20.0 * (1.0 + 15.0 * snap)
        };
        let swirl =
            (0.25 + 1.2 * parts.snare + 0.5 * parts.fill) * (1.0 - 0.8 * tight) + 1.0 * scatter;
        let drag = if scatter > 0.0 {
            6.0
        } else {
            4.2 + 24.0 * snap
        };
        self.stream_clock += dt * (0.5 + 0.7 * music.energy);
        // Short trails: they add onto the particles drawn over them, and
        // light past 1 would clip channel by channel, washing a color out.
        let keep = 0.5 + 0.1 * scatter;

        // The camera: the two shapes' vantages, eased, then the music's
        // moves on top.
        let side = if section.unwrap_or(0) % 2 == 1 {
            -1.0
        } else {
            1.0
        };
        let a = rig(self.from, music.beats, side, self.from_vantage);
        let b = rig(self.to, music.beats, side, self.to_vantage);
        // A change on the beat cuts most of the way to the new vantage on
        // its own frame and settles the rest; one without a beat eases.
        let ease = if self.morph > 0.0 {
            smooth(morph)
        } else {
            1.0 - (1.0 - CAMERA_JUMP) * (-since_change * CAMERA_SETTLE).exp()
        };
        let mut eye = mix3(a.eye, b.eye, ease);
        let look = mix3(a.look, b.look, ease);
        // Each snare tips the picture the other way, a step you can see;
        // a landing throws it over.
        let roll = a.roll + (b.roll - a.roll) * ease + 0.3 * land * side + 0.3 * (self.swap - 0.5);
        let mut focal = a.focal + (b.focal - a.focal) * ease;
        let toward = sub(look, eye);
        let dolly = 0.2 * self.push + 0.15 * tight * (1.0 - rush) - 0.03 * self.lunge - 0.15 * land;
        eye = mix3(eye, look, dolly);
        // The landing's own frame slams in, then the lens punches wide.
        let slam = (-(time - self.landed).max(0.0) * 14.0).exp();
        focal *= (1.0 - 0.07 * self.push)
            * (1.0 + 0.25 * tight * (1.0 - rush))
            * (1.0 - 0.2 * land)
            * (1.0 + 0.6 * slam);
        let forward = normalized(toward);
        let flat_right = normalized(cross(forward, [0.0, 1.0, 0.0]));
        let flat_up = cross(flat_right, forward);
        let (s, c) = roll.sin_cos();
        let right = [
            flat_right[0] * c + flat_up[0] * s,
            flat_right[1] * c + flat_up[1] * s,
            flat_right[2] * c + flat_up[2] * s,
        ];
        let up = cross(right, forward);
        self.eye = eye;
        self.forward = forward;

        Cues {
            form: [
                self.from as f32,
                self.to as f32,
                morph,
                self.scattered
                    .map_or(-since_change.min(100.0), |at| 1.0 + (time - at)),
            ],
            forces: Forces {
                force: [pull, swirl, drag, dt],
                // Apart, everything flies from the shockwave's middle;
                // together, a kick's blast from the shape's.
                blast: if self.scattered.is_some() {
                    [self.burst[0], self.burst[1], self.burst[2], blast]
                } else {
                    [0.0, 0.0, 0.0, blast]
                },
                // The stream's last value is 2 while apart: then every
                // particle sits exactly on its place in the burst
                // (`particles_update.glsl`), which moves too fast to chase.
                // Between 1 and 2 on a hit's frame: each particle jumps
                // that far past 1 of the way to its new place at once.
                stream: [
                    self.stream_clock,
                    (parts.melody - 0.5) * 1.6,
                    parts.lead,
                    if self.scattered.is_some() {
                        2.0
                    } else if since_change == 0.0 && self.morph == 0.0 {
                        1.0 + CHANGE_JUMP
                    } else if snared {
                        1.0 + SNARE_JUMP
                    } else {
                        0.5
                    },
                ],
            },
            moves: [self.twist, self.swap, squeeze, self.spin],
            camera: Camera {
                eye: [eye[0], eye[1], eye[2], focal],
                right: [right[0], right[1], right[2], 0.0],
                up: [up[0], up[1], up[2], 0.0],
                forward: [forward[0], forward[1], forward[2], 0.0],
            },
            trail: keep.powf(dt * 60.0),
        }
    }
}

/// Sets this frame's moves on a program: the shapes, the camera, and the
/// stream (any the program reads).
unsafe fn set_cues(gl: &Gl, program: &Program, cues: &Cues) {
    unsafe {
        set_vec4(gl, program, "uSwarmForm", cues.form);
        set_vec4(gl, program, "uSwarmMove", cues.moves);
        set_vec4(gl, program, "uSwarmStream", cues.forces.stream);
        set_vec4(gl, program, "uSwarmBlast", cues.forces.blast);
        set_vec4(gl, program, "uSwarmEye", cues.camera.eye);
        set_vec4(gl, program, "uSwarmRight", cues.camera.right);
        set_vec4(gl, program, "uSwarmUp", cues.camera.up);
        set_vec4(gl, program, "uSwarmForward", cues.camera.forward);
    }
}

/// The scene: the engine, its shapes, and its moves.
pub struct Swarm {
    particles: Particles,
    targets: Program,
    choreography: Choreography,
    /// The look the swarm is drawing; a new one starts it over.
    seed: Option<f32>,
    cues: Option<Cues>,
}

impl Swarm {
    /// # Safety
    /// Needs the GL context current, with its state saved (`Saved`).
    pub unsafe fn new(
        gl: &Gl,
        compile: &mut dyn FnMut(&str, &str, &str) -> Option<Program>,
    ) -> Option<Self> {
        unsafe {
            let vertex = format!("#version 300 es\n{}", super::gpu::FULLSCREEN);
            let targets = compile(
                "swarm_targets.glsl",
                &vertex,
                &particles::formation_source(include_str!("shaders/swarm_targets.glsl")),
            )?;
            let Some(particles) =
                Particles::new(gl, compile, particles::SIDE, particles::FILM_SIDE)
            else {
                use glow::HasContext;
                gl.delete_program(targets.program);
                return None;
            };
            Some(Self {
                particles,
                targets,
                choreography: Choreography::new(0.0),
                seed: None,
                cues: None,
            })
        }
    }

    /// Before the scene's own pass: this frame's shapes, then a step.
    ///
    /// # Safety
    /// Needs the GL context current, inside the renderer's saved state.
    pub unsafe fn before(
        &mut self,
        gl: &Gl,
        music: &Music,
        seed: f32,
        fresh: bool,
        prepare: &Prepare<'_>,
    ) {
        unsafe {
            if fresh || self.seed != Some(seed) {
                self.seed = Some(seed);
                self.choreography = Choreography::new(seed);
                self.particles.reset();
            }
            let cues = self
                .choreography
                .step(music, music.section.map(|section| section.index));
            self.cues = Some(cues);
            let form = |program: &Program| {
                prepare(program);
                set_cues(gl, program, &cues);
            };
            self.particles.form(gl, &self.targets, &form);
            self.particles.step(gl, &cues.forces, prepare);
        }
    }

    /// The scene's own pass: how long its trails last, and the camera.
    ///
    /// # Safety
    /// Needs the GL context current, with `program` in use.
    pub unsafe fn bind(&self, gl: &Gl, program: &Program) {
        unsafe {
            if let Some(cues) = &self.cues {
                set_f32(gl, program, "uSwarmTrail", cues.trail);
                set_cues(gl, program, cues);
            }
        }
    }

    /// After the scene's own pass: the particles, onto `target`.
    ///
    /// # Safety
    /// Needs the GL context current, inside the renderer's saved state.
    pub unsafe fn after(&self, gl: &Gl, target: &Target, prepare: &Prepare<'_>) {
        unsafe {
            let Some(cues) = self.cues else { return };
            // Sized for 612 rows (the scene at 85% of 720p), larger or
            // smaller with the scene; as bright in all, however many.
            let size = 3.0 * target.height as f32 / 612.0;
            let gain = 0.55 * 32_768.0 / self.particles.count() as f32;
            let draw = |program: &Program| {
                prepare(program);
                set_cues(gl, program, &cues);
            };
            self.particles.draw(gl, target, size, gain, &draw);
        }
    }

    pub fn delete(self, gl: &Gl) {
        use glow::HasContext;
        unsafe {
            gl.delete_program(self.targets.program);
        }
        self.particles.delete(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::super::music::Parts;
    use super::*;

    fn music(time: f32, beats: f32) -> Music {
        Music {
            time,
            dt: 1.0 / 60.0,
            drive: 0.0,
            beats,
            bar: (beats / 4.0).fract(),
            beat_pulse: 0.0,
            bar_pulse: 0.0,
            kick: 0.0,
            accent: 0.0,
            bands: [0.0; 4],
            levels: [0.0; 8],
            energy: 0.6,
            tension: 0.0,
            drop: 0.0,
            intensity: 0.6,
            ceiling: 1.0,
            beat_seconds: 0.5,
            on_beat: false,
            on_downbeat: false,
            drop_landed: false,
            surge: false,
            section: None,
            live: true,
            analyzed: true,
            parts: Parts::default(),
        }
    }

    /// Play `seconds` of a steady 120 BPM song from `start`, 60 frames a
    /// second, `change` shaping each frame. The cues of every frame.
    fn play(
        choreography: &mut Choreography,
        start: f32,
        seconds: f32,
        mut change: impl FnMut(&mut Music),
    ) -> Vec<(f32, Cues)> {
        let frames = (seconds * 60.0) as usize;
        (0..frames)
            .map(|frame| {
                let time = start + frame as f32 / 60.0;
                let mut frame = music(time, time * 2.0);
                change(&mut frame);
                (time, choreography.step(&frame, Some(0)))
            })
            .collect()
    }

    #[test]
    fn the_same_seed_makes_the_same_moves() {
        let shapes = |seed: f32| {
            let mut choreography = Choreography::new(seed);
            play(&mut choreography, 0.0, 120.0, |_| {})
                .iter()
                .map(|(_, cues)| cues.form[1])
                .collect::<Vec<_>>()
        };
        assert_eq!(shapes(0.37), shapes(0.37));
        assert_ne!(shapes(0.37), shapes(0.81));
    }

    #[test]
    fn shapes_change_on_the_downbeat_after_a_phrase() {
        let mut choreography = Choreography::new(0.5);
        let frames = play(&mut choreography, 0.0, 70.0, |_| {});
        let mut changes = Vec::new();
        for pair in frames.windows(2) {
            let (_, before) = pair[0];
            let (time, after) = pair[1];
            if after.form[1] != before.form[1] {
                // Never the same shape twice in a row.
                assert_ne!(after.form[0], after.form[1]);
                assert_eq!(after.form[0], before.form[1]);
                changes.push(time);
            }
        }
        // 120 BPM: a bar is 2 s, a phrase of 8 bars 16 s.
        assert_eq!(changes.len(), 4, "{changes:?}");
        for (index, time) in changes.iter().enumerate() {
            let bars = time / 2.0;
            assert!((bars - bars.round()).abs() < 0.02, "{time} is no downbeat");
            assert!((time - 16.0 * (index + 1) as f32).abs() < 0.05, "{time}");
        }
    }

    #[test]
    fn a_new_section_changes_the_shape_at_its_first_downbeat() {
        let mut choreography = Choreography::new(0.2);
        let mut section = 0;
        let frames: Vec<(f32, Cues)> = (0..600)
            .map(|frame| {
                let time = frame as f32 / 60.0;
                if time > 5.3 {
                    section = 1;
                }
                (
                    time,
                    choreography.step(&music(time, time * 2.0), Some(section)),
                )
            })
            .collect();
        let changed = frames
            .windows(2)
            .find(|pair| pair[1].1.form[1] != pair[0].1.form[1])
            .map(|pair| pair[1].0);
        let changed = changed.expect("no change");
        assert!((changed - 6.0).abs() < 0.02, "{changed}");
    }

    #[test]
    fn a_drop_blows_the_shape_apart_for_four_beats() {
        let mut choreography = Choreography::new(0.7);
        // Land a drop on a downbeat, at 10 s (bar 5).
        let frames = play(&mut choreography, 0.0, 14.0, |frame| {
            frame.drop = if frame.time >= 10.0 {
                (-(frame.time - 10.0) / 2.0).exp()
            } else {
                0.0
            };
        });
        let at = |time: f32| {
            frames
                .iter()
                .find(|(t, _)| *t >= time - 1e-4)
                .map(|(_, cues)| *cues)
                .expect("no frame")
        };
        let landed = at(10.0);
        assert!(landed.forces.blast[3] > 2.0, "{landed:?}");
        assert_eq!(landed.form[3], 1.0);
        assert!(
            landed.forces.force[0] < 40.0,
            "only a soft spring while apart"
        );
        // Still apart through the next beat, the seconds counting...
        let apart = at(11.9);
        assert!((apart.form[3] - 2.9).abs() < 0.02, "{apart:?}");
        // ...and back together on the fourth beat after, pulling hard,
        // into a new shape, all at once.
        let back = at(12.0);
        assert_eq!(back.form[3], 0.0);
        assert_ne!(back.form[1], landed.form[1]);
        assert!(back.forces.force[0] > 40.0, "{back:?}");
        assert!(at(12.3).form[2] >= 1.0);
    }

    #[test]
    fn every_move_hits_on_its_own_frame() {
        // A phrase's change: the new shape, a flash, most of the camera's
        // move and most of every particle's, all on the downbeat's frame.
        let mut choreography = Choreography::new(0.5);
        let frames = play(&mut choreography, 0.0, 17.0, |_| {});
        let hit = frames
            .iter()
            .position(|(_, cues)| cues.form[1] != frames[0].1.form[1])
            .expect("no change");
        let (time, cues) = frames[hit];
        assert!((time - 16.0).abs() < 0.02, "{time}");
        assert_eq!(cues.form[2], 1.0, "the whole flock moves on at once");
        assert_eq!(cues.form[3], 0.0, "the flash is on the hit");
        assert_eq!(cues.forces.stream[3], 1.0 + CHANGE_JUMP);
        assert_eq!(frames[hit + 1].1.forces.stream[3], 0.5);
        let moved = |frame: usize| {
            let (a, b) = (frames[frame - 1].1.camera.eye, frames[frame].1.camera.eye);
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        for after in 1..30 {
            assert!(
                moved(hit) > moved(hit + after),
                "the camera moves most on the hit"
            );
        }

        // A snare: the twist, the colors, the roll, and a jump, all on its
        // frame and none after.
        let mut choreography = Choreography::new(0.3);
        let frames = play(&mut choreography, 0.0, 2.0, |frame| {
            let since = frame.time - 1.0;
            frame.parts.snare = if since >= 0.0 {
                (-since * 8.0).exp()
            } else {
                0.0
            };
        });
        let hit = frames
            .iter()
            .position(|(time, _)| *time >= 1.0 - 1e-4)
            .unwrap();
        assert_eq!(frames[hit - 1].1.moves[0], 0.0);
        assert_eq!(frames[hit].1.moves[0], SNARE_TWIST);
        assert_eq!(frames[hit].1.moves[1], 1.0);
        assert_eq!(frames[hit].1.forces.stream[3], 1.0 + SNARE_JUMP);
        assert_eq!(frames[hit + 1].1.moves[..2], frames[hit + 2].1.moves[..2]);

        // A kick: the camera is pushed in furthest on its frame.
        let mut choreography = Choreography::new(0.3);
        let frames = play(&mut choreography, 0.0, 2.0, |frame| {
            let since = frame.time - 1.0;
            frame.kick = if since >= 0.0 {
                (-since * 12.0).exp()
            } else {
                0.0
            };
        });
        let hit = frames
            .iter()
            .position(|(time, _)| *time >= 1.0 - 1e-4)
            .unwrap();
        let focal = |frame: usize| frames[frame].1.camera.eye[3];
        assert!(frames[hit].1.forces.blast[3] > 0.0);
        for after in 1..20 {
            assert!(
                focal(hit) < focal(hit + after),
                "the push is deepest on the kick"
            );
        }
    }

    #[test]
    fn only_a_new_kick_blasts() {
        let mut choreography = Choreography::new(0.1);
        let frames = play(&mut choreography, 0.0, 2.0, |frame| {
            // A kick on each beat, falling away.
            frame.kick = (-(frame.beats.fract() * 0.5) * 12.0).exp();
        });
        let blasts = frames
            .iter()
            .filter(|(_, cues)| cues.forces.blast[3] > 0.0)
            .count();
        // Four beats in two seconds, the first on the first frame.
        assert_eq!(blasts, 4);
    }

    #[test]
    fn trails_last_as_long_at_any_frame_rate() {
        let mut fast = Choreography::new(0.3);
        let mut slow = Choreography::new(0.3);
        let a = fast.step(&music(0.0, 0.0), None);
        let a = a.trail * fast.step(&music(1.0 / 60.0, 0.0), None).trail;
        let _ = slow.step(&music(0.0, 0.0), None);
        let b = slow.step(&music(2.0 / 60.0, 0.0), None).trail;
        // Two frames at 60 and one at 30 keep the same light, near enough
        // (the first frame of each counts a sixtieth).
        assert!((a - b).abs() < 1e-3, "{a} vs {b}");
    }
}
