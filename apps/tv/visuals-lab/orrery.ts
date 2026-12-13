/*
 * The Orrery scene's rig in the lab: the camera, the orbits, the moments
 * of a build and a landing, and the cover's average colour, worked out
 * once a frame as `apps/tv/src/visuals/orrery.rs` does and handed to the
 * shaders as `uOrrery*`. Keep the two in step: both check themselves
 * against `apps/tv/src/visuals/fixtures/orrery-rig.json` (`orrery.test.ts`
 * here, `cargo test -p music-tv orrery` there).
 */

type Vec3 = [number, number, number]
type Vec4 = [number, number, number, number]

const NOW = -Math.PI / 2
const AHEAD = 6.0
const SUN_R = 0.3
const RADII = [0.62, 0.85, 1.08, 1.32, 1.58] as const
const SIDE = 256

/** What the rig is worked out from, as `orrery::Input`. */
export interface OrreryInput {
  readonly beats: number
  readonly beat_seconds: number
  readonly section: number
  readonly seed: number
  readonly scene_time: number
  readonly cue_in: number
  readonly cue_build: number
  readonly cue_since: number
  readonly cue_landed: number
  readonly drop: number
  readonly hit: number
  readonly snare: number
  readonly bass: number
}

/** The rig, as `orrery::Rig`: each a `vec4` uniform. */
export interface OrreryRig {
  readonly eye: Vec4
  readonly right: Vec4
  readonly up: Vec4
  readonly forward: Vec4
  readonly orbits: ReadonlyArray<Vec4>
  readonly moment: Vec4
  readonly more: Vec4
  readonly build: Vec4
}

// The rig is f32 on the TV: round as it does, so the hashes agree.
const f = Math.fround
const fract = (x: number) => f(x - Math.floor(x))
const clamp = (x: number, lo: number, hi: number) =>
  Math.min(hi, Math.max(lo, x))
const smoothstep = (e0: number, e1: number, x: number) => {
  const t = clamp((x - e0) / (e1 - e0), 0, 1)
  return t * t * (3 - 2 * t)
}
const sign = (x: number) => (x > 0 ? 1 : x < 0 ? -1 : 0)

/** `hash12` in helpers.glsl, in f32. */
const K = f(0.1031)
const L = f(33.33)
const hash12 = (x: number, y: number) => {
  const p = [fract(f(x * K)), fract(f(y * K)), fract(f(x * K))]
  const [a = 0, b = 0, c = 0] = p
  const d = f(f(f(a * f(b + L)) + f(b * f(c + L))) + f(c * f(a + L)))
  const [q0, q1, q2] = [f(a + d), f(b + d), f(c + d)]
  return fract(f(f(q0 + q1) * q2))
}

const normalize = ([x, y, z]: Vec3): Vec3 => {
  const length = Math.max(Math.hypot(x, y, z), 1e-6)
  return [x / length, y / length, z / length]
}
const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
]
const UP: Vec3 = [0, 1, 0]

/** As `orrery::Rig::new`. */
export const orreryRig = (given: OrreryInput): OrreryRig => {
  const input: OrreryInput = {
    beats: f(given.beats),
    beat_seconds: f(given.beat_seconds),
    section: f(given.section),
    seed: f(given.seed),
    scene_time: f(given.scene_time),
    cue_in: f(given.cue_in),
    cue_build: f(given.cue_build),
    cue_since: f(given.cue_since),
    cue_landed: f(given.cue_landed),
    drop: f(given.drop),
    hit: f(given.hit),
    snare: f(given.snare),
    bass: f(given.bass),
  }
  const beat = Math.max(input.beat_seconds, 0.2)
  const cued = input.cue_in <= 98 ? 1 : 0
  const landed = Math.max(input.drop, smoothstep(0, 0.15, input.cue_landed))
  const since = clamp(input.cue_since / (8 * beat), 0, 1)
  const punch =
    input.cue_since <= 30
      ? landed * Math.exp(-(Math.max(input.cue_since, 0) / beat) * 1.4)
      : 0
  const nova = input.cue_since >= 0 ? landed * (1 - since) : 0
  const after = landed * smoothstep(16, 10, input.cue_since / beat)
  const tight = cued * smoothstep(4 * beat, 0, input.cue_in)
  const last = cued * smoothstep(2 * beat, 0.15 * beat, input.cue_in)
  const w = Math.max(cued * clamp(input.cue_build, 0, 1), tight)

  const block = Math.floor(Math.floor(f(input.beats / 4)) / 8)
  const h = hash12(
    f(f(input.section * f(7.31)) + f(1.7)),
    f(f(f(block * f(3.17)) + 0.5) + input.seed),
  )
  const k = hash12(
    f(f(block * f(5.9)) + f(2.3)),
    f(f(input.section * f(1.3)) + f(input.seed * 11)),
  )
  const sideOfBlock = 1.5 * (h - 0.5)
  const height = 0.3 + 0.42 * k
  const distance = 2.35 + 0.75 * fract(f(h * f(7.7)))
  const lit = Math.floor(f(fract(f(k * f(5.3))) * 5))

  const turn = hash12(f(input.seed * f(13.1)), f(4.2)) < 0.5 ? 1 : -1
  const look = 8 - 4 * w - 1.5 * tight - 1 * last
  const scale =
    (1 - 0.3 * w - 0.15 * tight - 0.4 * last) *
    (1 + 0.7 * punch + 0.15 * after) *
    (1 + 0.12 * input.hit)

  const phase = fract(input.beats)
  const nod = (1 - phase) * (1 - phase)
  const step =
    0.07 * turn * (Math.floor(input.beats) + 1 - Math.exp(-phase * 14))
  const sway =
    0.22 * Math.sin(input.scene_time * 0.13 + input.seed * 6) +
    0.02 * input.scene_time +
    step * (1 - last) +
    0.6 * last * sign(sideOfBlock + 1e-3)
  const side = sideOfBlock + sway
  const azimuth = NOW + side + 0.45 * w * sign(side + 1e-3)
  const elevation =
    height +
    (0.08 - height) * Math.sqrt(w) +
    0.55 * punch +
    0.2 * after +
    0.06 * input.hit +
    0.04 * input.bass +
    0.025 * nod
  const dist =
    distance *
    (1 - 0.25 * w - 0.1 * tight - 0.4 * last) *
    (1 - 0.18 * punch) *
    (1 - 0.1 * input.hit) *
    (1 - 0.06 * input.snare)
  const pos: Vec3 = [
    Math.cos(azimuth) * Math.cos(elevation) * dist,
    Math.sin(elevation) * dist,
    Math.sin(azimuth) * Math.cos(elevation) * dist,
  ]
  const fw0 = normalize([-pos[0], -pos[1], -pos[2]])
  const rt0 = normalize(cross(fw0, UP))
  const target: Vec3 = [
    ((-rt0[0] * 0.3 * dist) / 2.6) * (1 - last),
    -0.08 * (1 - last),
    ((-rt0[2] * 0.3 * dist) / 2.6) * (1 - last),
  ]
  const fw = normalize([
    target[0] - pos[0],
    target[1] - pos[1],
    target[2] - pos[2],
  ])
  const rt = normalize(cross(fw, UP))
  const up0 = cross(rt, fw)
  const roll = 0.6 * last * sign(sideOfBlock + 1e-3)
  const [s, c] = [Math.sin(roll), Math.cos(roll)]
  const right = [0, 1, 2].map(i => (rt[i] ?? 0) * c + (up0[i] ?? 0) * s)
  const up = [0, 1, 2].map(i => (up0[i] ?? 0) * c - (rt[i] ?? 0) * s)
  const lens = 1.2 * (1 + 0.15 * w + 0.5 * last) * (1 - 0.22 * punch)

  const fan =
    (0.06 + 0.1 * fract(f(f(f(sideOfBlock) * f(3.7)) + 0.5))) * (1 - w)
  const open = 0.6 * punch + 0.2 * after
  const orbits = RADII.map((radius, i): Vec4 => {
    const k = i + 1
    const alt = i % 2 === 0 ? 1 : -1
    const twist = i === 1 ? 0.3 : 0.12
    const tilt =
      i === 3
        ? 0
        : alt * (fan * 0.6 * k + open * (0.35 + 0.22 * k) + input.snare * twist)
    return [radius * scale, Math.sin(tilt), Math.cos(tilt), tilt]
  })

  const sun =
    ((SUN_R * scale) / (1 + 0.5 * punch)) *
    (1 + 0.16 * input.hit + 0.03 * input.bass)
  const shell = SUN_R + since * 3.6 * scale
  const reach = Math.min(AHEAD, look * beat)
  const beatsLeft = input.cue_in / beat
  const rate = beatsLeft > 4 ? 1 : beatsLeft > 1 ? 2 : 4
  const decay = 1 - fract(f(input.beats * rate))
  const riser = w * (1 - last * 0.4) * decay * decay * decay
  return {
    eye: [pos[0], pos[1], pos[2], lens],
    right: [right[0] ?? 0, right[1] ?? 0, right[2] ?? 0, scale],
    up: [up[0] ?? 0, up[1] ?? 0, up[2] ?? 0, look],
    forward: [fw[0], fw[1], fw[2], turn],
    orbits,
    moment: [lit, tight, punch, nova],
    more: [shell, sun, reach, w],
    build: [riser, rate, 0, 0],
  }
}

/** As `orrery::cover_light`: the cover's average colour and the chrome. */
export const coverLight = (rgba: ArrayLike<number>, hot: Vec3): Vec4 => {
  const peak = Math.max(hot[0], hot[1], hot[2], 1e-3)
  const chrome = (0.3 * hot[0] + 0.55 * hot[1] + 0.15 * hot[2]) / peak
  if (rgba.length < SIDE * SIDE * 4) return [0.3, 0.3, 0.3, chrome]
  const sum = [0, 0, 0]
  for (let i = 0; i < 3; i++)
    for (let j = 0; j < 3; j++) {
      const x = Math.min(SIDE - 1, Math.floor((0.17 + 0.33 * i) * SIDE))
      const y = Math.min(SIDE - 1, Math.floor((0.17 + 0.33 * j) * SIDE))
      const at = (y * SIDE + x) * 4
      for (let channel = 0; channel < 3; channel++)
        sum[channel] = (sum[channel] ?? 0) + (rgba[at + channel] ?? 0) / 255
    }
  return [(sum[0] ?? 0) / 9, (sum[1] ?? 0) / 9, (sum[2] ?? 0) / 9, chrome]
}

interface OrreryProgram {
  readonly uniforms: Map<string, WebGLUniformLocation>
}

/** The lab engine's part: the cover it holds, and the uniforms to set. */
export const makeOrrery = (gl: WebGL2RenderingContext) => {
  let rgba: ArrayLike<number> = []
  const setCover = (pixels: ArrayLike<number>) => {
    rgba = pixels
  }
  const setUniforms = (p: OrreryProgram, input: OrreryInput, hot: Vec3) => {
    const eyeAt = p.uniforms.get('uOrreryEye')
    if (eyeAt === undefined) return
    const rig = orreryRig(input)
    gl.uniform4f(eyeAt, ...rig.eye)
    const v4 = (name: string, value: Vec4) => {
      const at = p.uniforms.get(name)
      if (at !== undefined) gl.uniform4f(at, ...value)
    }
    v4('uOrreryRight', rig.right)
    v4('uOrreryUp', rig.up)
    v4('uOrreryForward', rig.forward)
    v4('uOrreryMoment', rig.moment)
    v4('uOrreryMore', rig.more)
    v4('uOrreryBuild', rig.build)
    v4('uOrreryCover', coverLight(rgba, hot))
    const orbitsAt =
      p.uniforms.get('uOrreryOrbits') ?? p.uniforms.get('uOrreryOrbits[0]')
    if (orbitsAt !== undefined) gl.uniform4fv(orbitsAt, rig.orbits.flat())
  }
  return { setCover, setUniforms }
}
