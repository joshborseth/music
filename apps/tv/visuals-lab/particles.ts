/*
 * The particle engine and the Swarm scene, as the TV runs them
 * (`apps/tv/src/visuals/particles.rs`, `swarm.rs`): the particles' state in
 * integer textures (RGBA32UI, read with `texelFetch`), a formation pass
 * that writes each particle's target, an update pass, and one point a
 * particle added onto the scene. `choreography` matches `swarm.rs`'s
 * `Choreography`; keep the two in step.
 */

export interface LabProgram {
  readonly program: WebGLProgram
  readonly uniforms: Map<string, WebGLUniformLocation>
}

export interface LabTarget {
  readonly texture: WebGLTexture
  readonly framebuffer: WebGLFramebuffer
  readonly width: number
  readonly height: number
}

/** What the simulations read of the lab's music. */
export interface SimMusic {
  readonly time: number
  readonly beats: number
  readonly beatSeconds: number
  readonly kick: number
  readonly drop: number
  readonly energy: number
  readonly section: string
  /** How far a build has wound up (0 to 1); the TV's `tension`. */
  readonly tension?: number
  /** The song's choreography this frame (`moments.ts`'s `Cues`). */
  readonly cue?: {
    readonly until: number
    readonly build: number
    readonly since: number
    readonly landed: number
  }
  readonly parts: {
    readonly snare: number
    readonly fill: number
    readonly lead: number
    readonly melody: number
    readonly bass: number
    readonly stop: number
  }
}

/** What a simulation needs from the lab's engine. */
export interface SimTools {
  readonly gl: WebGL2RenderingContext
  readonly program: (
    label: string,
    vertex: string,
    fragment: string,
  ) => LabProgram | null
  readonly shaderText: (name: string) => string
  readonly makeTarget: (width: number, height: number) => LabTarget
}

/** Sets the music's uniforms and the scene's inputs, as for the scene. */
export type Prepare = (program: LabProgram) => void

/** A scene that simulates before it draws (the TV's `sims.rs`). */
export interface Sim {
  readonly ready: boolean
  before: (music: SimMusic, seed: number, prepare: Prepare) => void
  bind: (program: LabProgram) => void
  after: (target: LabTarget, prepare: Prepare) => void
  /** Start over, as when the scene comes on again. */
  reset: () => void
}

export const STATE_UNIT = 11
export const STATE2_UNIT = 12
/** The particle texture: one particle a texel (`particles::SIDE`). The
 * lab draws the TV's count; a film draws `particles::FILM_SIDE`. */
export const SIDE: [number, number] = [128, 128]

const VERSION = '#version 300 es\n'

/** A fragment shader that writes integer state (`formation_source`). */
export const stateSource = (tools: SimTools, body: string): string =>
  VERSION +
  tools.shaderText('common.glsl') +
  tools.shaderText('particles.glsl') +
  tools.shaderText('helpers.glsl') +
  body

export const fullscreenVertex = (tools: SimTools): string =>
  VERSION + tools.shaderText('fullscreen.vert')

export interface State {
  readonly texture: WebGLTexture
  readonly framebuffer: WebGLFramebuffer
  readonly width: number
  readonly height: number
}

/** An integer texture to draw into (`State::new`), or null. */
export const makeState = (
  gl: WebGL2RenderingContext,
  width: number,
  height: number,
  format: 'rgba' | 'rg',
): State | null => {
  const texture = gl.createTexture()
  gl.bindTexture(gl.TEXTURE_2D, texture)
  gl.texImage2D(
    gl.TEXTURE_2D,
    0,
    format === 'rg' ? gl.RG32UI : gl.RGBA32UI,
    width,
    height,
    0,
    format === 'rg' ? gl.RG_INTEGER : gl.RGBA_INTEGER,
    gl.UNSIGNED_INT,
    null,
  )
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  const framebuffer = gl.createFramebuffer()
  gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer)
  gl.framebufferTexture2D(
    gl.FRAMEBUFFER,
    gl.COLOR_ATTACHMENT0,
    gl.TEXTURE_2D,
    texture,
    0,
  )
  if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE)
    return null
  return { texture, framebuffer, width, height }
}

export const beginState = (gl: WebGL2RenderingContext, state: State) => {
  gl.bindFramebuffer(gl.FRAMEBUFFER, state.framebuffer)
  gl.viewport(0, 0, state.width, state.height)
  gl.invalidateFramebuffer(gl.FRAMEBUFFER, [gl.COLOR_ATTACHMENT0])
}

export const bindUnit = (
  gl: WebGL2RenderingContext,
  program: LabProgram,
  name: string,
  unit: number,
  texture: WebGLTexture | null,
) => {
  const at = program.uniforms.get(name)
  if (at === undefined) return
  gl.activeTexture(gl.TEXTURE0 + unit)
  gl.bindTexture(gl.TEXTURE_2D, texture)
  gl.uniform1i(at, unit)
}

export const setVec4 = (
  gl: WebGL2RenderingContext,
  program: LabProgram,
  name: string,
  value: readonly [number, number, number, number],
) => {
  const at = program.uniforms.get(name)
  if (at !== undefined) gl.uniform4f(at, ...value)
}

export const setFloat = (
  gl: WebGL2RenderingContext,
  program: LabProgram,
  name: string,
  value: number,
) => {
  const at = program.uniforms.get(name)
  if (at !== undefined) gl.uniform1f(at, value)
}

const fullscreen = (gl: WebGL2RenderingContext) =>
  gl.drawArrays(gl.TRIANGLES, 0, 3)

// THE ENGINE ------------------------------------------------------------

type Vec4 = [number, number, number, number]

export interface Forces {
  readonly force: Vec4
  readonly blast: Vec4
  readonly stream: Vec4
}

/** The engine (`Particles`): its state, targets, and programs. */
export const makeParticles = (tools: SimTools, side: [number, number]) => {
  const { gl } = tools
  const update = tools.program(
    'particles_update.glsl',
    fullscreenVertex(tools),
    stateSource(tools, tools.shaderText('particles_update.glsl')),
  )
  const draw = tools.program(
    'particles.vert',
    VERSION +
      tools.shaderText('common.glsl') +
      tools.shaderText('particles.glsl') +
      tools.shaderText('helpers.glsl') +
      tools.shaderText('particles.vert'),
    VERSION +
      tools.shaderText('common.glsl') +
      tools.shaderText('particles.frag'),
  )
  const a = makeState(gl, side[0], side[1], 'rgba')
  const b = makeState(gl, side[0], side[1], 'rgba')
  const targets = makeState(gl, side[0], side[1], 'rgba')
  if (
    update === null ||
    draw === null ||
    a === null ||
    b === null ||
    targets === null
  )
    return null
  let states: [State, State] = [a, b]
  let reset = true
  const count = side[0] * side[1]

  const form = (formation: LabProgram, prepare: Prepare) => {
    beginState(gl, targets)
    gl.useProgram(formation.program)
    prepare(formation)
    bindUnit(gl, formation, 'uState', STATE_UNIT, states[0].texture)
    gl.activeTexture(gl.TEXTURE0 + STATE2_UNIT)
    gl.bindTexture(gl.TEXTURE_2D, null)
    fullscreen(gl)
  }

  const step = (forces: Forces, prepare: Prepare) => {
    const [now, next] = states
    beginState(gl, next)
    gl.useProgram(update.program)
    prepare(update)
    bindUnit(gl, update, 'uState', STATE_UNIT, now.texture)
    bindUnit(gl, update, 'uState2', STATE2_UNIT, targets.texture)
    setVec4(gl, update, 'uSwarmForce', forces.force)
    setVec4(gl, update, 'uSwarmBlast', forces.blast)
    setVec4(gl, update, 'uSwarmStream', forces.stream)
    setFloat(gl, update, 'uSwarmReset', reset ? 1 : 0)
    fullscreen(gl)
    states = [next, now]
    reset = false
  }

  const drawOnto = (
    target: LabTarget,
    size: number,
    gain: number,
    prepare: Prepare,
  ) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, target.framebuffer)
    gl.viewport(0, 0, target.width, target.height)
    gl.useProgram(draw.program)
    prepare(draw)
    bindUnit(gl, draw, 'uState', STATE_UNIT, states[0].texture)
    bindUnit(gl, draw, 'uState2', STATE2_UNIT, targets.texture)
    setFloat(gl, draw, 'uSwarmSize', size)
    setFloat(gl, draw, 'uSwarmGain', gain)
    gl.enable(gl.BLEND)
    gl.blendEquation(gl.FUNC_ADD)
    gl.blendFunc(gl.ONE, gl.ONE)
    gl.drawArrays(gl.POINTS, 0, count)
    gl.disable(gl.BLEND)
  }

  return {
    form,
    step,
    draw: drawOnto,
    reset: () => {
      reset = true
    },
  }
}

// THE SWARM'S MOVES -------------------------------------------------------

const RIBBON = 0
const TUNNEL = 1
const COVER = 2
// The landscape, shape 3 (TERRAIN in swarm.rs), is the one left over.
const SHAPES = 4
const PHRASE_BARS = 8
const MORPH_SECONDS = 1.2
const CHANGE_JUMP = 0.9
const SNARE_JUMP = 0.35
const CAMERA_JUMP = 0.65
const CAMERA_SETTLE = 9
const NO_BEAT_SECONDS = 20
const NO_BEAT_BARS_SECONDS = 4
const KICK_RISE = 0.2
const SNARE_RISE = 0.3
const DROP_RISE = 0.3
const BURST_AHEAD = 1.7
const BIG_LANDING = 0.3
const APART_BEATS = 3.5
const APART_SECONDS = 1.2
const LONGEST_STEP = 1 / 20
const SNARE_TWIST = 0.42
/** `cues::FAR`: no build under way. */
const FAR = 99

type Vec3 = [number, number, number]

/** The camera (`swarm.rs`'s `Camera`). */
export interface Camera {
  readonly eye: Vec4
  readonly right: Vec4
  readonly up: Vec4
  readonly forward: Vec4
}

export interface Cues {
  readonly form: Vec4
  readonly forces: Forces
  readonly moves: Vec4
  readonly camera: Camera
  readonly trail: number
}

interface Rig {
  readonly eye: Vec3
  readonly look: Vec3
  readonly roll: number
  readonly focal: number
}

/** `swarm.rs`'s `rig`: where the camera sees each shape from. */
const rig = (
  shape: number,
  beats: number,
  side: number,
  vantage: number,
): Rig => {
  const PI = Math.PI
  const TAU = 2 * PI
  if (shape === RIBBON) {
    const yaw = side * (vantage * TAU + (beats * TAU) / 64)
    const distance = 4.3 + 1.2 * vantage + 0.6 * Math.sin((beats * PI) / 23)
    const height = 1.9 + 0.9 * Math.sin((beats * PI) / 32 + vantage * 5)
    return {
      eye: [Math.sin(yaw) * distance, height, Math.cos(yaw) * distance],
      look: [0, -0.3, 0],
      roll: 0.15 * Math.sin((beats * PI) / 16),
      focal: 0.8,
    }
  }
  if (shape === TUNNEL) {
    return {
      eye: [
        0.35 * Math.sin((beats * PI) / 8),
        0.25 * Math.sin((beats * PI) / 12 + 1),
        4.2,
      ],
      look: [
        0.6 * side * Math.sin((beats * PI) / 16),
        0.35 * Math.sin((beats * PI) / 20),
        -6,
      ],
      roll: side * (0.35 * Math.sin((beats * PI) / 16) + (beats * TAU) / 128),
      focal: 0.7,
    }
  }
  if (shape === COVER) {
    const yaw = side * 0.45 * Math.sin((beats * PI) / 32 + vantage * 6)
    const pitch = 0.3 * Math.sin((beats * PI) / 24 + 1)
    const distance = 3.5 + 0.3 * Math.sin((beats * PI) / 24)
    return {
      eye: [
        Math.sin(yaw) * Math.cos(pitch) * distance,
        Math.sin(pitch) * distance,
        Math.cos(yaw) * Math.cos(pitch) * distance,
      ],
      look: [0, 0, 0],
      roll: 0.1 * side * Math.sin((beats * PI) / 16),
      focal: 0.95,
    }
  }
  // Low over the landscape (TERRAIN), banking.
  const x = side * 1.4 * Math.sin((beats * PI) / 32 + vantage * 4)
  return {
    eye: [x, 0.25 + 0.3 * Math.abs(Math.sin((beats * PI) / 16)), 4.6],
    look: [x * 0.4, -0.9, -6],
    roll: -x * 0.12,
    focal: 0.75,
  }
}

const mix3 = (a: Vec3, b: Vec3, f: number): Vec3 => [
  a[0] + (b[0] - a[0]) * f,
  a[1] + (b[1] - a[1]) * f,
  a[2] + (b[2] - a[2]) * f,
]
const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
]
const normalized = (a: Vec3): Vec3 => {
  const length = Math.max(1e-6, Math.hypot(a[0], a[1], a[2]))
  return [a[0] / length, a[1] / length, a[2] / length]
}
const smooth = (x: number): number => {
  const t = Math.min(1, Math.max(0, x))
  return t * t * (3 - 2 * t)
}

/** `swarm.rs`'s `Choreography`: the same moves from the same music. */
export const choreography = (seed: number) => {
  // As the TV works it out, in 32-bit floats.
  const scaled = Math.fround(
    Math.fround(Math.min(1, Math.max(0, seed))) * 16777215,
  )
  let random = (Math.imul(Math.floor(scaled), 2654435761) | 1) >>> 0
  const nextRandom = (): number => {
    random ^= random << 13
    random >>>= 0
    random ^= random >>> 17
    random ^= random << 5
    random >>>= 0
    return random
  }
  let from = COVER
  let to = COVER
  let fromVantage = seed
  let toVantage = seed
  let changed = 0
  let morphSeconds = MORPH_SECONDS
  let bar: number | null = null
  let beat: number | null = null
  let barsOn = 0
  let barChanged = 0
  let section: string | null = null
  let sectionChanged = false
  let lastTime: number | null = null
  let lastKick = 0
  let lastSnare = 0
  let lastDrop = 0
  let lastSince = Infinity
  let scattered: number | null = null
  let reformed = -Infinity
  let landed = -Infinity
  let eyeWas: Vec3 = [0, 0, 4.3]
  let forwardWas: Vec3 = [0, 0, -1]
  let burst: Vec3 = [0, 0, 0]
  let streamClock = seed * 40
  let push = 0
  let lunge = 0
  let snares = 0
  let twist = 0
  let swap = 0
  let spin = seed * 6

  const change = (time: number, morph: number) => {
    const step = 1 + (nextRandom() % (SHAPES - 1))
    from = to
    to = (to + step) % SHAPES
    fromVantage = toVantage
    toVantage = (nextRandom() >>> 8) / 16777216
    changed = time
    morphSeconds = morph
    barsOn = 0
  }

  return (music: SimMusic): Cues => {
    const time = music.time
    let dt: number
    if (lastTime === null) {
      changed = time
      barChanged = time
      dt = 1 / 60
    } else dt = Math.min(LONGEST_STEP, Math.max(0, time - lastTime))
    lastTime = time
    if (music.section !== section) {
      if (section !== null) sectionChanged = true
      section = music.section
    }
    const thisBar = Math.floor(music.beats / 4)
    const downbeat = bar !== null && thisBar > bar
    if (bar !== thisBar) {
      bar = thisBar
      barChanged = time
    }
    const thisBeat = Math.floor(music.beats)
    const newBeat = beat !== null && thisBeat > beat
    beat = thisBeat

    const parts = music.parts
    const cue = music.cue ?? { until: FAR, build: 0, since: FAR, landed: 0 }
    const planned =
      cue.since < lastSince && cue.since < 0.1 && cue.landed >= BIG_LANDING
    lastSince = cue.since
    const dropped = music.drop - lastDrop > DROP_RISE || planned
    lastDrop = music.drop
    let blast = 0
    if (dropped && scattered === null) {
      scattered = time
      landed = time
      burst = [
        eyeWas[0] + BURST_AHEAD * forwardWas[0],
        eyeWas[1] + BURST_AHEAD * forwardWas[1],
        eyeWas[2] + BURST_AHEAD * forwardWas[2],
      ]
      blast += 16
    }
    const beatless = time - barChanged > NO_BEAT_BARS_SECONDS
    if (scattered !== null) {
      const apart = time - scattered
      if (
        (newBeat && apart >= music.beatSeconds * APART_BEATS) ||
        (beatless && apart > APART_SECONDS)
      ) {
        scattered = null
        reformed = time
        sectionChanged = false
        change(time, 0)
      }
    } else if (downbeat) {
      barsOn++
      if (barsOn >= PHRASE_BARS || sectionChanged) {
        sectionChanged = false
        change(time, 0)
      }
    } else if (beatless && time - changed > NO_BEAT_SECONDS) {
      change(time, MORPH_SECONDS)
    }

    const rise = music.kick - lastKick
    lastKick = music.kick
    let kicked = 0
    if (rise > KICK_RISE) {
      kicked = rise * (0.7 + 1.2 * music.energy)
      push = Math.min(1.5, push + rise)
    }
    push *= Math.exp(-dt * 7)
    const snared = parts.snare - lastSnare > SNARE_RISE
    if (snared) snares++
    lastSnare = parts.snare
    twist = snares * SNARE_TWIST
    swap = snares % 2

    const building = cue.until < FAR
    const tight = Math.pow(
      Math.max(music.tension ?? 0, building ? cue.build : 0),
      1.5,
    )
    const rush = building
      ? Math.min(
          1,
          Math.max(0, 1 - cue.until / Math.max(0.1, music.beatSeconds)),
        )
      : 0
    lunge = Math.max(rush * rush, lunge * Math.exp(-dt * 3))
    const land = Math.exp(-Math.max(0, time - landed) * 2.2)
    spin += dt * (0.15 + 0.3 * music.energy + 2.2 * tight + 3 * rush)
    const squeeze = Math.min(0.9, 0.9 * tight * (1 - rush) + 0.9 * rush)
    blast += kicked * (1 - squeeze)

    const scatter = scattered !== null ? 1 : 0
    const snap = Math.exp(-Math.max(0, time - reformed) * 2.5)
    const sinceChange = Math.max(0, time - changed)
    const morph = morphSeconds > 0 ? Math.min(1, sinceChange / morphSeconds) : 1
    const pull = scatter > 0 ? 30 : 20 * (1 + 15 * snap)
    const swirl =
      (0.25 + 1.2 * parts.snare + 0.5 * parts.fill) * (1 - 0.8 * tight) +
      1 * scatter
    const drag = scatter > 0 ? 6 : 4.2 + 24 * snap
    streamClock += dt * (0.5 + 0.7 * music.energy)
    const keep = 0.5 + 0.1 * scatter

    const side = section !== null && sectionIndex(section) % 2 === 1 ? -1 : 1
    const a = rig(from, music.beats, side, fromVantage)
    const b = rig(to, music.beats, side, toVantage)
    const ease =
      morphSeconds > 0
        ? smooth(morph)
        : 1 - (1 - CAMERA_JUMP) * Math.exp(-sinceChange * CAMERA_SETTLE)
    let eye = mix3(a.eye, b.eye, ease)
    const look = mix3(a.look, b.look, ease)
    const roll =
      a.roll + (b.roll - a.roll) * ease + 0.3 * land * side + 0.3 * (swap - 0.5)
    let focal = a.focal + (b.focal - a.focal) * ease
    const toward: Vec3 = [look[0] - eye[0], look[1] - eye[1], look[2] - eye[2]]
    const dolly =
      0.2 * push + 0.15 * tight * (1 - rush) - 0.03 * lunge - 0.15 * land
    eye = mix3(eye, look, dolly)
    const slam = Math.exp(-Math.max(0, time - landed) * 14)
    focal *=
      (1 - 0.07 * push) *
      (1 + 0.25 * tight * (1 - rush)) *
      (1 - 0.2 * land) *
      (1 + 0.6 * slam)
    const forward = normalized(toward)
    const flatRight = normalized(cross(forward, [0, 1, 0]))
    const flatUp = cross(flatRight, forward)
    const s = Math.sin(roll)
    const c = Math.cos(roll)
    const right: Vec3 = [
      flatRight[0] * c + flatUp[0] * s,
      flatRight[1] * c + flatUp[1] * s,
      flatRight[2] * c + flatUp[2] * s,
    ]
    const up = cross(right, forward)
    eyeWas = eye
    forwardWas = forward

    return {
      form: [
        from,
        to,
        morph,
        scattered === null
          ? -Math.min(100, sinceChange)
          : 1 + (time - scattered),
      ],
      forces: {
        force: [pull, swirl, drag, dt],
        blast:
          scattered !== null
            ? [burst[0], burst[1], burst[2], blast]
            : [0, 0, 0, blast],
        stream: [
          streamClock,
          (parts.melody - 0.5) * 1.6,
          parts.lead,
          scattered !== null
            ? 2
            : sinceChange === 0 && morphSeconds === 0
              ? 1 + CHANGE_JUMP
              : snared
                ? 1 + SNARE_JUMP
                : 0.5,
        ],
      },
      moves: [twist, swap, squeeze, spin],
      camera: {
        eye: [eye[0], eye[1], eye[2], focal],
        right: [right[0], right[1], right[2], 0],
        up: [up[0], up[1], up[2], 0],
        forward: [forward[0], forward[1], forward[2], 0],
      },
      trail: Math.pow(keep, dt * 60),
    }
  }
}

/** The lab names its sections; the TV numbers them. A stable number from
 * the name stands in, so the camera's side flips from one to the next. */
const sectionIndex = (name: string): number => {
  let hash = 0
  for (let i = 0; i < name.length; i++)
    hash = (hash * 31 + name.charCodeAt(i)) | 0
  return Math.abs(hash)
}

/** `swarm.rs`'s `set_cues`: the shapes, the camera, the stream, the blast. */
const setCues = (
  gl: WebGL2RenderingContext,
  program: LabProgram,
  cues: Cues,
) => {
  setVec4(gl, program, 'uSwarmForm', cues.form)
  setVec4(gl, program, 'uSwarmMove', cues.moves)
  setVec4(gl, program, 'uSwarmStream', cues.forces.stream)
  setVec4(gl, program, 'uSwarmBlast', cues.forces.blast)
  setVec4(gl, program, 'uSwarmEye', cues.camera.eye)
  setVec4(gl, program, 'uSwarmRight', cues.camera.right)
  setVec4(gl, program, 'uSwarmUp', cues.camera.up)
  setVec4(gl, program, 'uSwarmForward', cues.camera.forward)
}

// THE SCENE -----------------------------------------------------------------

/** Swarm (`swarm.rs`'s `Swarm`). */
export const makeSwarm = (tools: SimTools): Sim => {
  const { gl } = tools
  const targets = tools.program(
    'swarm_targets.glsl',
    fullscreenVertex(tools),
    stateSource(tools, tools.shaderText('swarm_targets.glsl')),
  )
  const particles = makeParticles(tools, SIDE)
  let moves = choreography(0)
  let seed: number | null = null
  let cues: Cues | null = null
  return {
    ready: targets !== null && particles !== null,
    before: (music, newSeed, prepare) => {
      if (targets === null || particles === null) return
      if (seed !== newSeed) {
        seed = newSeed
        moves = choreography(newSeed)
        particles.reset()
      }
      const now = moves(music)
      cues = now
      particles.form(targets, program => {
        prepare(program)
        setCues(gl, program, now)
      })
      particles.step(now.forces, prepare)
    },
    bind: program => {
      if (cues === null) return
      setFloat(gl, program, 'uSwarmTrail', cues.trail)
      setCues(gl, program, cues)
    },
    after: (target, prepare) => {
      const now = cues
      if (now === null) return
      const count = SIDE[0] * SIDE[1]
      particles?.draw(
        target,
        (3.0 * target.height) / 612,
        (0.55 * 32768) / count,
        program => {
          prepare(program)
          setCues(gl, program, now)
        },
      )
    },
    reset: () => {
      seed = null
    },
  }
}
