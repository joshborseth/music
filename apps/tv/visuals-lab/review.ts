/*
 * The review page (`review.html`): filmstrips and numbers for judging a
 * scene's motion, colour, and fit to the music from PNG files alone.
 *
 * A script (Playwright, `~/.cache/music-shots/review.ts`) calls
 * `labReview.setup(scenes)` once, which leaves every other scene's shaders
 * uncompiled (so one scene's broken shader can't break a review of
 * another) and reports shader errors, then `labReview.strip(options)` and
 * `labReview.metrics(options)`.
 *
 * Every frame is drawn through the lab's own engine (lab.ts's `makeEngine`:
 * scene, glow, picture, screen, the feedback and the simulations stepping)
 * at 60 frames a second from a few seconds before the first frame shown,
 * so feedback and particle scenes look as they would on the TV.
 */

import { type MomentMusic, hit } from './moments.ts'

// WHAT THE PAGE BORROWS FROM THE LAB ------------------------------------------

type Rgb = [number, number, number]

/** What the review reads of a frame of music (the lab's `Music`). */
export interface ReviewMusic extends MomentMusic {
  readonly time: number
  readonly section: string
  readonly parts: MomentMusic['parts'] & { readonly hat: number }
}

interface ReviewEngine<M> {
  frame: (
    music: M,
    dt: number,
    a: number,
    b: number,
    mix: number,
    screen: [number, number],
  ) => void
  setCover: (source: HTMLCanvasElement | HTMLImageElement) => void
  setHistory: (rows: Uint8Array, age: number) => void
  setSide: (on: boolean, noShade?: boolean) => void
  clearScenes: () => void
  scenes: ReadonlyArray<{ seed: number; started: number }>
}

interface ReviewSceneDef {
  readonly name: string
  readonly file: string
}

/** A frame of a real song (lab.rs), as far as the review reads it. */
interface ReviewFrame {
  readonly t: number
  readonly historyAge: number
}

interface ReviewSong<F extends ReviewFrame> {
  readonly videoId: string
  readonly title?: string
  readonly windows: ReadonlyArray<{
    readonly start: number
    readonly end: number
    readonly history?: string
    readonly frames: ReadonlyArray<F>
  }>
}

export interface ReviewLab<M extends ReviewMusic, F extends ReviewFrame> {
  readonly scenes: ReadonlyArray<ReviewSceneDef>
  readonly makeEngine: (
    gl: WebGL2RenderingContext,
    width: number,
    height: number,
  ) => ReviewEngine<M>
  readonly madeUpSong: (bpm: number) => (time: number) => M
  readonly strongColors: (pixels: Uint8ClampedArray) => Array<Rgb>
  /** The lab's shader errors, `label: log`, as they come. */
  readonly errors: Array<string>
  /** Which programs (by label) the lab leaves uncompiled. */
  readonly skipped: { test: (label: string) => boolean }
  readonly songMusic: (frame: F) => M
  readonly fromHex: (hex: string) => Uint8Array
  readonly drawOverlay: (
    context: CanvasRenderingContext2D,
    cover: CanvasImageSource | null,
    width: number,
    height: number,
    title: string,
  ) => void
}

// THE MADE-UP SONG -------------------------------------------------------------

const BPM = 124
const BEAT = 60 / BPM
const BAR = 4 * BEAT
/** The made-up song's drop lands on bar 20 (lab.ts's `madeUpSong`). */
const LANDING_BAR = 20
const FPS = 60

// COVERS -----------------------------------------------------------------------

const COVER = 256

/** Covers with very different palettes, drawn here. */
const COVERS: Record<string, (context: CanvasRenderingContext2D) => void> = {
  // Pale, washed-out sky blue and white: a cover that gives grey mush.
  pale: c => {
    const sky = c.createLinearGradient(0, 0, 0, COVER)
    sky.addColorStop(0, '#b9d7ec')
    sky.addColorStop(0.6, '#dcebf5')
    sky.addColorStop(1, '#f4f8fb')
    c.fillStyle = sky
    c.fillRect(0, 0, COVER, COVER)
    c.fillStyle = 'rgba(255,255,255,0.85)'
    for (const [x, y, r] of [
      [60, 70, 34],
      [100, 62, 40],
      [140, 76, 30],
      [180, 150, 26],
      [210, 144, 32],
      [40, 190, 22],
    ] as const) {
      c.beginPath()
      c.arc(x, y, r, 0, Math.PI * 2)
      c.fill()
    }
    c.fillStyle = '#8fb4cf'
    c.font = `300 ${COVER * 0.1}px system-ui`
    c.fillText('soft morning', COVER * 0.12, COVER * 0.9)
  },
  // Hot reds, oranges, and yellows.
  hot: c => {
    const sun = c.createRadialGradient(150, 110, 10, 128, 128, 190)
    sun.addColorStop(0, '#fff3a0')
    sun.addColorStop(0.25, '#ffc21a')
    sun.addColorStop(0.55, '#ff6a00')
    sun.addColorStop(1, '#a8000f')
    c.fillStyle = sun
    c.fillRect(0, 0, COVER, COVER)
    c.fillStyle = '#d10a1e'
    for (let i = 0; i < 6; i++) c.fillRect(0, 170 + i * 15, COVER, 6)
    c.fillStyle = '#2a0204'
    c.font = `900 ${COVER * 0.16}px system-ui`
    c.fillText('FUEGO', COVER * 0.08, COVER * 0.95)
  },
  // A black-and-white photo: a face-like shape, light, grain.
  bw: c => {
    const back = c.createLinearGradient(0, 0, COVER, COVER)
    back.addColorStop(0, '#1a1a1a')
    back.addColorStop(1, '#5c5c5c')
    c.fillStyle = back
    c.fillRect(0, 0, COVER, COVER)
    const light = c.createRadialGradient(110, 100, 5, 110, 110, 110)
    light.addColorStop(0, '#f2f2f2')
    light.addColorStop(0.5, '#9a9a9a')
    light.addColorStop(1, 'rgba(40,40,40,0)')
    c.fillStyle = light
    c.beginPath()
    c.ellipse(118, 112, 62, 80, -0.15, 0, Math.PI * 2)
    c.fill()
    c.fillStyle = '#0c0c0c'
    c.fillRect(0, 196, COVER, 60)
    c.fillStyle = '#d8d8d8'
    c.font = `600 ${COVER * 0.09}px Georgia, serif`
    c.fillText('NOCTURNE', COVER * 0.08, COVER * 0.9)
    const grain = c.getImageData(0, 0, COVER, COVER)
    let seed = 99
    for (let i = 0; i < grain.data.length; i += 4) {
      seed = (seed * 1103515245 + 12345) >>> 0
      const n = ((seed >>> 16) % 41) - 20
      for (let k = 0; k < 3; k++)
        grain.data[i + k] = Math.max(
          0,
          Math.min(255, (grain.data[i + k] ?? 0) + n),
        )
    }
    c.putImageData(grain, 0, 0)
  },
  // Many colours: teal, magenta, yellow, purple.
  multi: c => {
    const colors = ['#00b3a6', '#e6007e', '#ffd400', '#6a1fb5']
    colors.forEach((color, i) => {
      c.fillStyle = color
      c.fillRect((i % 2) * 128, Math.floor(i / 2) * 128, 128, 128)
    })
    c.fillStyle = '#ffd400'
    c.beginPath()
    c.arc(128, 128, 54, 0, Math.PI * 2)
    c.fill()
    c.fillStyle = '#00b3a6'
    c.beginPath()
    c.arc(128, 128, 30, 0, Math.PI * 2)
    c.fill()
    c.fillStyle = '#ffffff'
    c.font = `800 ${COVER * 0.1}px system-ui`
    c.fillText('PRISM', COVER * 0.06, COVER * 0.95)
  },
}

const coverCanvas = (draw: (context: CanvasRenderingContext2D) => void) => {
  const canvas = document.createElement('canvas')
  canvas.width = COVER
  canvas.height = COVER
  const context = canvas.getContext('2d')
  if (context !== null) draw(context)
  return canvas
}

/** A cover by name (`pale`, `hot`, `bw`, `multi`) or by URL (data: works). */
const loadCover = async (
  cover: string,
): Promise<HTMLCanvasElement | HTMLImageElement> => {
  const drawn = COVERS[cover]
  if (drawn !== undefined) return coverCanvas(drawn)
  const image = new Image()
  image.src = cover
  await image.decode()
  return image
}

const pixelsOf = (source: HTMLCanvasElement | HTMLImageElement) => {
  const canvas = coverCanvas(c => c.drawImage(source, 0, 0, COVER, COVER))
  return (
    canvas.getContext('2d')?.getImageData(0, 0, COVER, COVER).data ??
    new Uint8ClampedArray(COVER * COVER * 4)
  )
}

const hex = ([r, g, b]: Rgb) =>
  '#' +
  [r, g, b]
    .map(v =>
      Math.round(Math.min(1, Math.max(0, v)) * 255)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')

// PLAYING ----------------------------------------------------------------------

/** One frame to draw: its music, and a label when it is to be shown. */
interface Step<M> {
  readonly music: M
  readonly dt: number
  readonly show?: string
}

/** A stretch played from black: where it opens, then its frames. */
interface Run<M> {
  readonly open: (engine: ReviewEngine<M>) => void
  readonly steps: () => Iterable<Step<M>>
}

/** A moment to show: seconds into the song, and what to call it. */
interface Pick {
  readonly t: number
  readonly label: string
}

/**
 * The made-up song through `picks`, at 60 frames a second on a grid that
 * goes through `anchor` (the landing, so it is a frame of its own), from
 * `warm` seconds before each run of picks; picks further apart than that
 * play from black again, as their own run.
 */
const madeUpRuns = <M>(
  song: (bpm: number) => (time: number) => M,
  picks: ReadonlyArray<Pick>,
  anchor: number,
  warm: number,
): Array<Run<M>> => {
  // The first frame at or after each pick, as the TV would show it.
  const frameOf = (t: number) => Math.ceil((t - anchor) * FPS - 1e-6)
  const sorted = [...picks].sort((a, b) => a.t - b.t)
  const groups: Array<Array<Pick>> = []
  for (const pick of sorted) {
    const last = groups.at(-1)
    const lastPick = last?.at(-1)
    if (
      last !== undefined &&
      lastPick !== undefined &&
      pick.t - lastPick.t <= warm
    )
      last.push(pick)
    else groups.push([pick])
  }
  return groups.map(group => ({
    open: () => {},
    steps: function* () {
      const play = song(BPM)
      const shown = new Map<number, string>()
      for (const pick of group) shown.set(frameOf(pick.t), pick.label)
      const first = frameOf(group[0]?.t ?? 0) - Math.round(warm * FPS)
      const last = frameOf(group.at(-1)?.t ?? 0)
      for (let k = first; k <= last; k++) {
        const label = shown.get(k)
        yield {
          music: play(anchor + k / FPS),
          dt: 1 / FPS,
          ...(label === undefined ? {} : { show: label }),
        }
      }
    },
  }))
}

// THE STRIP --------------------------------------------------------------------

export interface StripOptions {
  readonly scene: string
  /** `groove`: two beats in the drop; `arc`: verse to build to landing to drop. */
  readonly kind: 'groove' | 'arc'
  /** A made-up cover's name or an image URL (data: works). */
  readonly cover?: string
  /** What to call the cover in the header (a URL is long). */
  readonly coverName?: string
  /** `tv`: the app's shade with lyrics showing and its words drawn on top; `bare`: no shade. */
  readonly shade?: 'tv' | 'bare'
  /** Each frame's size on screen; the scenes draw at 85%, as on the TV. */
  readonly width?: number
  readonly height?: number
  readonly columns?: number
  /** Seconds played before each run of frames. */
  readonly warm?: number
  /** A real song (see `loadSong`) instead of the made-up one. */
  readonly song?: boolean
  readonly title?: string
}

interface Tile {
  readonly image: HTMLCanvasElement
  readonly music: ReviewMusic
  readonly label: string
}

const meterColors: Record<string, string> = {
  kick: '#ff6b6b',
  snare: '#ffa94d',
  hat: '#ffe066',
  hit: '#ff4d8d',
  energy: '#38d39f',
  tension: '#ff8a3d',
  cue: '#b197fc',
  drop: '#ff6bd5',
}

const drawStrip = (
  tiles: ReadonlyArray<Tile>,
  header: string,
  cover: HTMLCanvasElement | HTMLImageElement,
  colors: ReadonlyArray<Rgb>,
  width: number,
  height: number,
  columnsWanted: number,
): string => {
  const columns = Math.max(1, Math.min(tiles.length, columnsWanted))
  const rows = Math.ceil(tiles.length / columns)
  const gap = 8
  const caption = 66
  const top = 58
  const out = document.createElement('canvas')
  out.width = columns * (width + gap) + gap
  out.height = top + rows * (height + caption + gap) + gap
  const c = out.getContext('2d')
  if (c === null) throw new Error('no 2D canvas')
  c.fillStyle = '#0b0d12'
  c.fillRect(0, 0, out.width, out.height)
  c.drawImage(cover, gap, 6, 44, 44)
  c.fillStyle = '#ece9f5'
  c.font = '600 16px system-ui, sans-serif'
  c.fillText(header, gap + 54, 22)
  c.font = '12px ui-monospace, monospace'
  c.fillStyle = '#8c88a0'
  c.fillText('cover colours:', gap + 54, 44)
  colors.forEach((color, i) => {
    const x = gap + 160 + i * 96
    c.fillStyle = hex(color)
    c.fillRect(x, 33, 22, 14)
    c.fillStyle = '#8c88a0'
    c.fillText(hex(color), x + 26, 44)
  })
  tiles.forEach(({ image, music, label }, index) => {
    const x = gap + (index % columns) * (width + gap)
    const y = top + Math.floor(index / columns) * (height + caption + gap)
    c.drawImage(image, x, y)
    const landing = label.includes('LANDING')
    if (landing) {
      c.strokeStyle = '#ff4d8d'
      c.lineWidth = 3
      c.strokeRect(x + 1.5, y + 1.5, width - 3, height - 3)
    }
    // The frame's place in the song, on the frame.
    c.font = '600 13px ui-monospace, monospace'
    const tag = label
    const tagWidth = c.measureText(tag).width + 10
    c.fillStyle = landing ? '#ff4d8d' : 'rgba(11,13,18,0.85)'
    c.fillRect(x + 4, y + 4, tagWidth, 19)
    c.fillStyle = '#ffffff'
    c.fillText(tag, x + 9, y + 18)
    const phase = music.beats - Math.floor(music.beats)
    c.fillStyle = '#ece9f5'
    c.font = '12px ui-monospace, monospace'
    // The beat count and where in its bar (`bar`, 0 on the downbeat).
    c.fillText(
      `${music.time.toFixed(3)}s  beat ${Math.floor(music.beats)}+${phase.toFixed(2)}  bar@${music.bar.toFixed(2)}  ${music.section}`,
      x,
      y + height + 14,
    )
    const cue = music.cue
    const cueValue =
      cue === undefined
        ? 0
        : Math.max(
            cue.build * cue.strength,
            cue.since < 99 ? cue.landed * Math.exp(-cue.since / 0.5) : 0,
          )
    const meters: Array<[string, number]> = [
      ['kick', music.kick],
      ['snare', music.parts.snare],
      ['hat', music.parts.hat],
      ['hit', hit(music)],
      ['energy', music.energy],
      ['tension', music.tension],
      ['cue', cueValue],
      ['drop', music.drop],
    ]
    const cell = width / 4
    meters.forEach(([name, value], i) => {
      const mx = x + (i % 4) * cell
      const my = y + height + 22 + Math.floor(i / 4) * 20
      c.fillStyle = '#8c88a0'
      c.font = '11px ui-monospace, monospace'
      c.fillText(name, mx, my + 10)
      const barX = mx + 50
      const barWidth = cell - 56
      c.fillStyle = '#2a2738'
      c.fillRect(barX, my, barWidth, 13)
      c.fillStyle = meterColors[name] ?? '#ffffff'
      c.fillRect(barX, my, barWidth * Math.min(1, Math.max(0, value)), 13)
      c.fillStyle = '#ffffff'
      c.font = '600 10px ui-monospace, monospace'
      c.fillText(value.toFixed(2), barX + 2, my + 10)
    })
  })
  return out.toDataURL('image/png')
}

// METRICS ----------------------------------------------------------------------

export interface MetricsOptions {
  readonly scene: string
  readonly cover?: string
  /** What to call the cover in the header (a URL is long). */
  readonly coverName?: string
  readonly shade?: 'tv' | 'bare'
  readonly width?: number
  readonly height?: number
  /** Seconds of each section measured. */
  readonly seconds?: number
  readonly warm?: number
}

const mean = (values: ReadonlyArray<number>) =>
  values.length === 0 ? 0 : values.reduce((a, b) => a + b, 0) / values.length

const pearson = (
  a: ReadonlyArray<number>,
  b: ReadonlyArray<number>,
): number => {
  const n = Math.min(a.length, b.length)
  if (n < 3) return 0
  const ma = mean(a.slice(0, n))
  const mb = mean(b.slice(0, n))
  let ab = 0
  let aa = 0
  let bb = 0
  for (let i = 0; i < n; i++) {
    const da = (a[i] ?? 0) - ma
    const db = (b[i] ?? 0) - mb
    ab += da * db
    aa += da * da
    bb += db * db
  }
  return aa === 0 || bb === 0 ? 0 : ab / Math.sqrt(aa * bb)
}

/**
 * How the picture's change follows `music`: Pearson at no lag, and the
 * best within ±12 frames (a positive lag: the picture changes after).
 */
const syncOf = (
  change: ReadonlyArray<number>,
  music: ReadonlyArray<number>,
) => {
  const round = (x: number) => Math.round(x * 1000) / 1000
  let bestLag = 0
  let best = -2
  for (let lag = -12; lag <= 12; lag++) {
    const a: Array<number> = []
    const b: Array<number> = []
    for (let i = 0; i < change.length; i++) {
      const j = i - lag
      if (j < 0 || j >= music.length) continue
      a.push(change[i] ?? 0)
      b.push(music[j] ?? 0)
    }
    const r = pearson(a, b)
    if (r > best) {
      best = r
      bestLag = lag
    }
  }
  return { r: round(pearson(change, music)), bestLag, bestR: round(best) }
}

interface SectionMeasure {
  change: Array<number>
  luma: Array<number>
  hit: Array<number>
  hitOnset: Array<number>
  kick: Array<number>
  snare: Array<number>
  coverage: Array<number>
  colourfulness: Array<number>
  hueSpread: Array<number>
  saturation: Array<number>
}

const GRID_X = 48
const GRID_Y = 27

/** One frame's pixels (RGBA, bottom row first) into the measures. */
const measure = (
  into: SectionMeasure,
  pixels: Uint8Array,
  width: number,
  height: number,
  previous: Float32Array | null,
  full: boolean,
): Float32Array => {
  const grid = new Float32Array(GRID_X * GRID_Y)
  const counts = new Float32Array(GRID_X * GRID_Y)
  let lumaSum = 0
  let lit = 0
  let satLit = 0
  let rgSum = 0
  let ybSum = 0
  let rgSq = 0
  let ybSq = 0
  const hues = new Float64Array(12)
  const n = width * height
  for (let i = 0; i < n; i++) {
    const r = (pixels[i * 4] ?? 0) / 255
    const g = (pixels[i * 4 + 1] ?? 0) / 255
    const b = (pixels[i * 4 + 2] ?? 0) / 255
    const y = 0.2126 * r + 0.7152 * g + 0.0722 * b
    lumaSum += y
    const cell =
      Math.min(GRID_Y - 1, Math.floor(((i / width) | 0) * (GRID_Y / height))) *
        GRID_X +
      Math.min(GRID_X - 1, Math.floor((i % width) * (GRID_X / width)))
    grid[cell] = (grid[cell] ?? 0) + y
    counts[cell] = (counts[cell] ?? 0) + 1
    if (!full) continue
    const max = Math.max(r, g, b)
    const min = Math.min(r, g, b)
    const sat = max === 0 ? 0 : (max - min) / max
    if (y > 0.08) {
      lit++
      satLit += sat
    }
    const rg = 255 * (r - g)
    const yb = 255 * (0.5 * (r + g) - b)
    rgSum += rg
    ybSum += yb
    rgSq += rg * rg
    ybSq += yb * yb
    if (max > min) {
      let hue =
        max === r
          ? ((g - b) / (max - min) + 6) % 6
          : max === g
            ? (b - r) / (max - min) + 2
            : (r - g) / (max - min) + 4
      hue /= 6
      const bin = Math.min(11, Math.floor(hue * 12))
      hues[bin] = (hues[bin] ?? 0) + sat * max
    }
  }
  for (let i = 0; i < grid.length; i++)
    grid[i] = (grid[i] ?? 0) / Math.max(1, counts[i] ?? 1)
  if (previous !== null) {
    let diff = 0
    for (let i = 0; i < grid.length; i++)
      diff += Math.abs((grid[i] ?? 0) - (previous[i] ?? 0))
    into.change.push(diff / grid.length)
  }
  into.luma.push(lumaSum / n)
  if (full) {
    into.coverage.push(lit / n)
    into.saturation.push(lit === 0 ? 0 : satLit / lit)
    const mrg = rgSum / n
    const myb = ybSum / n
    const srg = Math.sqrt(Math.max(0, rgSq / n - mrg * mrg))
    const syb = Math.sqrt(Math.max(0, ybSq / n - myb * myb))
    into.colourfulness.push(Math.hypot(srg, syb) + 0.3 * Math.hypot(mrg, myb))
    const total = hues.reduce((a, b) => a + b, 0)
    let entropy = 0
    for (const h of hues) {
      if (h <= 0 || total <= 0) continue
      const p = h / total
      entropy -= p * Math.log(p)
    }
    into.hueSpread.push(total <= 1e-6 ? 0 : entropy / Math.log(12))
  }
  return grid
}

/** Full-screen bright flashes a second: mean luma up >0.2 within 2 frames. */
const flashRate = (luma: ReadonlyArray<number>): number => {
  let flashes = 0
  let inFlash = false
  for (let i = 2; i < luma.length; i++) {
    const now = luma[i] ?? 0
    const rise = now - Math.min(luma[i - 1] ?? 0, luma[i - 2] ?? 0)
    if (rise > 0.2 && !inFlash) {
      flashes++
      inFlash = true
    } else if (rise <= 0.1) inFlash = false
  }
  return flashes / (luma.length / FPS)
}

const summary = (m: SectionMeasure) => {
  const round = (x: number, digits = 3) =>
    Math.round(x * 10 ** digits) / 10 ** digits
  // `change[i]` is the change into frame i + 1.
  const music = (values: ReadonlyArray<number>) => values.slice(1)
  return {
    motion: round(mean(m.change), 4),
    coverage: round(mean(m.coverage)),
    meanLuma: round(mean(m.luma)),
    colourfulness: round(mean(m.colourfulness), 1),
    hueSpread: round(mean(m.hueSpread)),
    saturation: round(mean(m.saturation)),
    flashRate: round(flashRate(m.luma), 2),
    sync: {
      hit: syncOf(m.change, music(m.hit)),
      hitOnset: syncOf(m.change, music(m.hitOnset)),
      kick: syncOf(m.change, music(m.kick)),
      snare: syncOf(m.change, music(m.snare)),
    },
  }
}

// THE PAGE ---------------------------------------------------------------------

/**
 * A program's label without its file type, its variant, or anything after
 * an underscore: `coral_step.glsl` and `skyline.vert` are `coral` and
 * `skyline`, `final.glsl (Shatter)` is `final`.
 */
const stemOf = (label: string): string =>
  label
    .replace(/\s*\(.*\)$/, '')
    .replace(/\.[a-z]+$/, '')
    .replace(/_.*$/, '')
    .toLowerCase()

/** Programs named for something other than their scene (particles.ts is Swarm's). */
const ALIASES: Record<string, string> = { particles: 'swarm' }

/** The passes every scene goes through. */
const SHARED = new Set(['final', 'bright', 'blur', 'present', 'shards'])

export const reviewPage = <M extends ReviewMusic, F extends ReviewFrame>(
  lab: ReviewLab<M, F>,
) => {
  const status = document.createElement('pre')
  document.body.append(status)
  const canvas = document.createElement('canvas')
  const gl = canvas.getContext('webgl2', {
    preserveDrawingBuffer: true,
    antialias: false,
  })
  if (gl === null) {
    status.textContent = 'No WebGL 2 here.'
    return
  }
  const context = gl
  let wanted: ReadonlyArray<string> | null = null
  const engines = new Map<string, ReviewEngine<M>>()
  let song: ReviewSong<F> | null = null
  let songCover: string | null = null

  const sceneIndex = (name: string): number => {
    const index = lab.scenes.findIndex(
      def => def.name.toLowerCase() === name.toLowerCase(),
    )
    if (index < 0)
      throw new Error(
        `no scene ${name}: ${lab.scenes.map(def => def.name).join(', ')}`,
      )
    return index
  }

  /**
   * Whose a program is, by its label: a scene's name, `shared` (the passes
   * every scene goes through), or `unknown`.
   */
  const ownerOfLabel = (label: string): string => {
    const stem = stemOf(label)
    const scene = ALIASES[stem] ?? stem
    const def = lab.scenes.find(d => stemOf(d.file) === scene)
    if (def !== undefined) return def.name
    return SHARED.has(stem) ? 'shared' : 'unknown'
  }

  /** A shader error (`label: log`): whose, its program, and the log. */
  const ownerOf = (error: string): { scene: string; label: string } => {
    const label = error.split(': ')[0] ?? ''
    return { scene: ownerOfLabel(label), label }
  }

  const engineAt = (width: number, height: number) => {
    if (wanted === null) throw new Error('call labReview.setup(scenes) first')
    const key = `${width}x${height}`
    let engine = engines.get(key)
    if (engine === undefined) {
      engine = lab.makeEngine(context, width, height)
      engines.set(key, engine)
    }
    return engine
  }

  /**
   * Compile only `scenes` (and the passes every scene shares) and report
   * the shader errors that matter to them: each with its scene (or
   * `shared`), its program, and the GLSL log.
   */
  const setup = (scenes: ReadonlyArray<string>) => {
    const indices = scenes.map(sceneIndex)
    wanted = indices.map(index => lab.scenes[index]?.name ?? '')
    const keep = new Set(wanted)
    // Another scene's programs aren't compiled; shared and unknown ones are.
    lab.skipped.test = label => {
      const owner = ownerOfLabel(label)
      return owner !== 'shared' && owner !== 'unknown' && !keep.has(owner)
    }
    const before = lab.errors.length
    engineAt(64, 36)
    const errors = lab.errors.slice(before).map(error => ({
      ...ownerOf(error),
      log: error,
    }))
    status.textContent = `review: ${wanted.join(', ')}; ${errors.length} shader errors`
    return { scenes: wanted, errors }
  }

  /** A real song's frames (lab.rs) and its cover, for `song: true`. */
  const loadSong = (
    data: ReviewSong<F> | string,
    cover?: string,
    title?: string,
  ) => {
    // The lab's own frames file (lab.rs), trusted as the song page does.
    const parsed: ReviewSong<F> =
      typeof data === 'string' ? JSON.parse(data) : data
    song = title === undefined ? parsed : { ...parsed, title }
    songCover = cover ?? null
    return {
      videoId: song.videoId,
      windows: song.windows.map(w => [w.start, w.end, w.frames.length]),
    }
  }

  /** A real song's frames, in runs, one per window holding picks. */
  const songRuns = (picks: ReadonlyArray<Pick>): Array<Run<M>> => {
    const data = song
    if (data === null) throw new Error('call labReview.loadSong first')
    const runs: Array<Run<M>> = []
    data.windows.forEach(window => {
      const inside = picks.filter(
        pick => pick.t >= window.start && pick.t <= window.end,
      )
      if (inside.length === 0) return
      // Each pick is the frame nearest its time.
      const shown = new Map<number, string>()
      for (const pick of inside) {
        let best = 0
        window.frames.forEach((frame, index) => {
          const was = window.frames[best]
          if (
            was === undefined ||
            Math.abs(frame.t - pick.t) < Math.abs(was.t - pick.t)
          )
            best = index
        })
        shown.set(best, pick.label)
      }
      const last = Math.max(...shown.keys())
      runs.push({
        open: engine => {
          if (window.history !== undefined)
            engine.setHistory(
              lab.fromHex(window.history),
              window.frames[0]?.historyAge ?? 0,
            )
        },
        steps: function* () {
          let previous: number | null = null
          for (let index = 0; index <= last; index++) {
            const frame = window.frames[index]
            if (frame === undefined) break
            const music = lab.songMusic(frame)
            const dt = previous === null ? 1 / FPS : frame.t - previous
            previous = frame.t
            const label = shown.get(index)
            yield { music, dt, ...(label === undefined ? {} : { show: label }) }
          }
        },
      })
    })
    return runs
  }

  /** Where a real song's beats fall: its frames' times and beat counts. */
  const songBeats = (): Array<[number, number]> => {
    const data = song
    if (data === null) return []
    const points: Array<[number, number]> = []
    for (const window of data.windows)
      for (const frame of window.frames)
        points.push([frame.t, lab.songMusic(frame).beats])
    return points.sort((a, b) => a[0] - b[0])
  }

  /** The first frame of a real song at or after `beats` (its beat counts). */
  const timeAtBeat = (points: ReadonlyArray<[number, number]>, beats: number) =>
    points.find(point => point[1] >= beats - 1e-6)?.[0] ?? 0

  const beatsAt = (points: ReadonlyArray<[number, number]>, t: number) => {
    let best: [number, number] | undefined
    for (const point of points)
      if (best === undefined || Math.abs(point[0] - t) < Math.abs(best[0] - t))
        best = point
    return best?.[1] ?? 0
  }

  /** The beat offsets of an arc around its landing, and their names. */
  const ARC_LANDING: ReadonlyArray<[number, string]> = [
    [-2, '-2 beats'],
    [-1, '-1 beat'],
    [0, 'LANDING'],
    [0.25, '+1/4 beat'],
    [1, '+1 beat'],
    [4, '+1 bar'],
  ]

  /**
   * The picks for a strip of the made-up song, or of a real song from
   * `moments` (seconds: `groove` the first downbeat of two beats to show;
   * `verse` and `build` lists; `landing` the drop's landing).
   */
  const picksFor = (
    kind: 'groove' | 'arc',
    moments?: {
      readonly groove?: number
      readonly verse?: ReadonlyArray<number>
      readonly build?: ReadonlyArray<number>
      readonly landing?: number
    },
  ): { picks: Array<Pick>; anchor: number } => {
    const label = (beatsFrom: number, beats: number) => {
      const sixths = Math.round((beats - beatsFrom) * 6)
      const whole = Math.floor(sixths / 6)
      const part = sixths % 6
      return `beat ${whole}${part === 0 ? '' : ` + ${part}/6`}`
    }
    if (song === null) {
      if (kind === 'groove') {
        // Bar 22, two bars into the drop: beats 88 and 89 (kick; kick and snare).
        const start = (LANDING_BAR + 2) * 4
        return {
          picks: Array.from({ length: 12 }, (_, i) => ({
            t: (start + i / 6) * BEAT + 1e-4,
            label: label(start, start + i / 6),
          })),
          anchor: start * BEAT + 1e-4,
        }
      }
      const landing = LANDING_BAR * BAR + 1e-4
      const bars: Array<[number, string]> = [
        // Two runs: the verse, then the build through the drop.
        [13, 'verse'],
        [14, 'verse'],
        [17.5, 'build'],
        [18.5, 'build'],
        [19, 'build, 1 bar to go'],
      ]
      return {
        picks: [
          ...bars.map(([bar, name]) => ({ t: bar * BAR + 1e-4, label: name })),
          ...ARC_LANDING.map(([beats, name]) => ({
            t: landing + beats * BEAT,
            label: name,
          })),
          { t: landing + 2 * BAR, label: '+2 bars' },
        ],
        anchor: landing,
      }
    }
    const points = songBeats()
    if (kind === 'groove') {
      const at = moments?.groove ?? 0
      const start = Math.round(beatsAt(points, at))
      return {
        picks: Array.from({ length: 12 }, (_, i) => ({
          t: timeAtBeat(points, start + i / 6),
          label: label(start, start + i / 6),
        })),
        anchor: 0,
      }
    }
    const landing = moments?.landing ?? 0
    const landingBeats = beatsAt(points, landing)
    return {
      picks: [
        ...(moments?.verse ?? []).map(t => ({ t, label: 'verse' })),
        ...(moments?.build ?? []).map(t => ({ t, label: 'build' })),
        ...ARC_LANDING.map(([beats, name]) => ({
          t: beats === 0 ? landing : timeAtBeat(points, landingBeats + beats),
          label: name,
        })),
      ],
      anchor: 0,
    }
  }

  /** Play `runs` through scene `index`, calling `each` after every frame. */
  const play = (
    engine: ReviewEngine<M>,
    index: number,
    runs: ReadonlyArray<Run<M>>,
    screen: [number, number],
    each: (step: Step<M>) => void,
  ) => {
    for (const run of runs) {
      engine.clearScenes()
      run.open(engine)
      let first = true
      for (const step of run.steps()) {
        const scene = engine.scenes[index]
        if (first && scene !== undefined) {
          // As if the scene had been on ten seconds when the run opens.
          scene.started = step.music.time - 10
          first = false
        }
        engine.frame(step.music, step.dt, index, index, 0, screen)
        each(step)
      }
    }
  }

  const coverFor = async (cover: string | undefined) =>
    loadCover(cover ?? (song !== null ? (songCover ?? 'multi') : 'multi'))

  const strip = async (
    options: StripOptions & {
      readonly moments?: Parameters<typeof picksFor>[1]
    },
  ): Promise<string> => {
    const index = sceneIndex(options.scene)
    if (wanted !== null && !wanted.includes(lab.scenes[index]?.name ?? ''))
      throw new Error(`${options.scene} was not set up`)
    const width = options.width ?? 400
    const height = options.height ?? 225
    const shade = options.shade ?? 'tv'
    canvas.width = width
    canvas.height = height
    const engine = engineAt(Math.round(width * 0.85), Math.round(height * 0.85))
    const cover = await coverFor(options.cover)
    engine.setCover(cover)
    engine.setSide(shade === 'tv', shade === 'bare')
    const { picks, anchor } = picksFor(options.kind, options.moments)
    const warm = options.warm ?? 4
    const runs =
      song !== null
        ? songRuns(picks)
        : madeUpRuns(lab.madeUpSong, picks, anchor, warm)
    const tiles: Array<Tile> = []
    const title =
      song !== null ? (song.title ?? song.videoId) : 'made-up song, 124 BPM'
    play(engine, index, runs, [width, height], step => {
      if (step.show === undefined) return
      const image = document.createElement('canvas')
      image.width = width
      image.height = height
      const c = image.getContext('2d')
      if (c === null) return
      c.drawImage(canvas, 0, 0)
      if (shade === 'tv') lab.drawOverlay(c, cover, width, height, title)
      tiles.push({ image, music: step.music, label: step.show })
    })
    const name = lab.scenes[index]?.name ?? options.scene
    const missing = picks.length - tiles.length
    if (tiles.length === 0)
      throw new Error(
        `none of the ${options.kind} moments is in the song's windows`,
      )
    const header =
      (options.title ??
        `${name} · ${options.kind} · cover ${options.coverName ?? options.cover ?? 'multi'} · shade ${shade} · ${title}`) +
      (missing > 0 ? `  (${missing} moments outside the frames' windows)` : '')
    return drawStrip(
      tiles,
      header,
      cover,
      lab.strongColors(pixelsOf(cover)),
      width,
      height,
      options.columns ?? 4,
    )
  }

  const empty = (): SectionMeasure => ({
    change: [],
    luma: [],
    hit: [],
    hitOnset: [],
    kick: [],
    snare: [],
    coverage: [],
    colourfulness: [],
    hueSpread: [],
    saturation: [],
  })

  /** Every frame of `seconds` from `from`, measured, after `warm`. */
  const measureSection = (
    engine: ReviewEngine<M>,
    index: number,
    from: number,
    seconds: number,
    warm: number,
    width: number,
    height: number,
  ) => {
    const into = empty()
    const pixels = new Uint8Array(width * height * 4)
    let previous: Float32Array | null = null
    let lastHit = 0
    let frame = 0
    const run: Run<M> = {
      open: () => {},
      steps: function* () {
        const play = lab.madeUpSong(BPM)
        const first = -Math.round(warm * FPS)
        const last = Math.round(seconds * FPS)
        for (let k = first; k < last; k++)
          yield {
            music: play(from + k / FPS),
            dt: 1 / FPS,
            ...(k >= 0 ? { show: '' } : {}),
          }
      },
    }
    play(engine, index, [run], [width, height], step => {
      if (step.show === undefined) return
      context.readPixels(
        0,
        0,
        width,
        height,
        context.RGBA,
        context.UNSIGNED_BYTE,
        pixels,
      )
      // Colour every third frame; change and luma every frame.
      previous = measure(into, pixels, width, height, previous, frame % 3 === 0)
      const h = hit(step.music)
      into.hit.push(h)
      into.hitOnset.push(Math.max(0, h - lastHit))
      lastHit = h
      into.kick.push(step.music.kick)
      into.snare.push(step.music.parts.snare)
      frame++
    })
    return summary(into)
  }

  /** Median ms a frame of scene `index`, drawn and waited for. */
  const timeScene = (index: number, frames: number): number | null => {
    const width = 384
    const height = 216
    canvas.width = width
    canvas.height = height
    const engine = engineAt(Math.round(width * 0.85), Math.round(height * 0.85))
    const play = lab.madeUpSong(BPM)
    const at = (LANDING_BAR + 1) * BAR
    const pixel = new Uint8Array(4)
    const times: Array<number> = []
    engine.clearScenes()
    for (let k = -10; k < frames; k++) {
      const music = play(at + k / FPS)
      // oxlint-disable-next-line foldkit/no-impure-call-at-decision-time
      const started = performance.now()
      engine.frame(music, 1 / FPS, index, index, 0, [width, height])
      context.readPixels(0, 0, 1, 1, context.RGBA, context.UNSIGNED_BYTE, pixel)
      // oxlint-disable-next-line foldkit/no-impure-call-at-decision-time
      if (k >= 0) times.push(performance.now() - started)
    }
    times.sort((a, b) => a - b)
    return times[Math.floor(times.length / 2)] ?? null
  }

  /**
   * The numbers for one scene: the drop (from bar 21) and the verse (from
   * bar 10), each `seconds` long, every frame read back at a small size;
   * and what a frame costs against Swarm's, timed in the same run.
   */
  const metrics = async (
    options: MetricsOptions & { readonly time?: boolean },
  ) => {
    const index = sceneIndex(options.scene)
    const width = options.width ?? 192
    const height = options.height ?? 108
    const seconds = options.seconds ?? 8
    const warm = options.warm ?? 3
    const shade = options.shade ?? 'bare'
    canvas.width = width
    canvas.height = height
    const engine = engineAt(width, height)
    const cover = await coverFor(options.cover)
    engine.setCover(cover)
    engine.setSide(shade === 'tv', shade === 'bare')
    const drop = measureSection(
      engine,
      index,
      (LANDING_BAR + 1) * BAR,
      seconds,
      warm,
      width,
      height,
    )
    const verse = measureSection(
      engine,
      index,
      10 * BAR,
      seconds,
      warm,
      width,
      height,
    )
    const result: Record<string, unknown> = {
      scene: lab.scenes[index]?.name,
      cover: options.coverName ?? options.cover ?? 'multi',
      shade,
      size: `${width}x${height}`,
      seconds,
      coverColours: lab.strongColors(pixelsOf(cover)).map(hex),
      drop,
      verse,
      motionDropVsVerse:
        verse.motion > 0
          ? Math.round((drop.motion / verse.motion) * 100) / 100
          : null,
    }
    if (options.time !== false) {
      const swarm = lab.scenes.findIndex(def => def.name === 'Swarm')
      const rounds = 3
      const mine: Array<number> = []
      const theirs: Array<number> = []
      for (let r = 0; r < rounds; r++) {
        const m = timeScene(index, 20)
        if (m !== null) mine.push(m)
        if (swarm >= 0 && wanted?.includes('Swarm') === true) {
          const t = timeScene(swarm, 20)
          if (t !== null) theirs.push(t)
        }
      }
      const median = (values: Array<number>) =>
        values.length === 0
          ? null
          : ([...values].sort((a, b) => a - b)[Math.floor(values.length / 2)] ??
            null)
      const ms = median(mine)
      const swarmMs = median(theirs)
      result.ms = ms === null ? null : Math.round(ms * 100) / 100
      result.swarmMs = swarmMs === null ? null : Math.round(swarmMs * 100) / 100
      result.costVsSwarm =
        ms !== null && swarmMs !== null && swarmMs > 0
          ? Math.round((ms / swarmMs) * 100) / 100
          : null
      result.timedAt = '384x216 screen, scene at 85%, the drop'
    }
    return result
  }

  const scenes = () => lab.scenes.map(def => def.name)
  const covers = () => Object.keys(COVERS)

  Object.assign(globalThis, {
    labReview: { setup, strip, metrics, loadSong, scenes, covers },
  })
  status.textContent =
    'labReview: setup(scenes), strip(options), metrics(options), loadSong(data, cover)'
}
