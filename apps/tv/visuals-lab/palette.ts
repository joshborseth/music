/*
 * The cover's palette, as the TV's `look.rs` makes it: the cover's two or
 * three real hues in OKLCH, completed to four with harmonies, each pushed
 * to its hue's most vivid color; a hot near-white and a deep shadow; and
 * how the music moves them each frame (`paint`). Keep the two in step:
 * `look.rs`'s `the_palette_matches_the_lab` checks numbers this gives.
 */

export type Rgb = [number, number, number]

const TAU = Math.PI * 2
const JOSHIFY: [Rgb, Rgb] = [
  [0.13, 0.83, 0.44],
  [0.15, 0.85, 0.95],
]
const BUCKETS = 36
const GREY_CHROMA = 0.03
const FULL_CHROMA = 0.08
const DARKEST = 0.25
const APART = 6
const SECOND_SHARE = 0.15
const VIVID_SHARE = 0.04
const COLORED_SHARE = 0.01
const LIGHTEST = 0.9
const DARKEST_VIVID = 0.55
const HOT: [number, number] = [0.93, 0.07]
const DEEP: [number, number] = [0.22, 0.1]
const DEEP_LEAN = 0.35
const COOL = 270 / 360
const SHADOW = 300 / 360
const NEON = [355, 200, 135, 305, 50, 265]
const SCHEMES: ReadonlyArray<[number, number, number]> = [
  [55, 180, -35],
  [150, 210, 40],
  [-50, 30, 165],
]

/** Hues in turns: the anchor, the second, two accents; the deep's hue. */
export interface Palette {
  readonly hues: [number, number, number, number]
  readonly deep: number
}

/** What the music does to the palette: the TV's `look::Mood`. */
export interface Mood {
  readonly turn: number
  readonly minor: number
  readonly chordChange: number
  readonly intensity: number
  readonly drive: number
}

export interface Painted {
  /** The anchor, `uColorA`. */
  readonly anchor: Rgb
  /** `uColorA` to `uColorF`, `uColorHot`, `uColorDeep`. */
  readonly named: ReadonlyArray<[string, Rgb]>
  readonly ring: [Rgb, Rgb, Rgb, Rgb]
  readonly shift: number
}

const rem1 = (x: number): number => ((x % 1) + 1) % 1

/** The TV's `motion::hash`. */
const hash = (input: number): number => {
  let x = input >>> 0
  x ^= x >>> 16
  x = Math.imul(x, 0x7feb352d)
  x ^= x >>> 15
  x = Math.imul(x, 0x846ca68b)
  x ^= x >>> 16
  return x >>> 0
}

const smoothstep = (from: number, to: number, x: number): number => {
  const t = Math.min(1, Math.max(0, (x - from) / (to - from)))
  return t * t * (3 - 2 * t)
}

const toward = (hue: number, to: number): number => rem1(to - hue + 0.5) - 0.5

const linearOf = (l: number, c: number, hue: number): Rgb => {
  const a = c * Math.cos(hue * TAU)
  const b = c * Math.sin(hue * TAU)
  const l_ = l + 0.3963377774 * a + 0.2158037573 * b
  const m_ = l - 0.1055613458 * a - 0.0638541728 * b
  const s_ = l - 0.0894841775 * a - 1.291485548 * b
  const [l3, m3, s3] = [l_ ** 3, m_ ** 3, s_ ** 3]
  return [
    4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
  ]
}

const inGamut = (rgb: Rgb): boolean =>
  rgb.every(channel => channel >= -1e-4 && channel <= 1 + 1e-4)

const maxChroma = (l: number, hue: number): number => {
  let low = 0
  let high = 0.4
  for (let i = 0; i < 16; i++) {
    const mid = 0.5 * (low + high)
    if (inGamut(linearOf(l, mid, hue))) low = mid
    else high = mid
  }
  return low
}

/** Where each hue is most vivid, every 5° (`target_lightness` in look.rs). */
const LIGHTNESS: ReadonlyArray<number> = Array.from(
  { length: 72 },
  (_, index) => {
    const h = index / 72
    let best = [0, 0.5]
    for (let step = 0; step < 70; step++) {
      const l = 0.3 + step * 0.01
      const c = maxChroma(l, h)
      if (c > (best[0] ?? 0)) best = [c, l]
    }
    return Math.min(LIGHTEST, Math.max(DARKEST_VIVID, best[1] ?? 0.5))
  },
)
const targetLightness = (hue: number): number => {
  const table = LIGHTNESS
  const at = rem1(hue) * 72
  const index = Math.min(71, Math.floor(at))
  const f = at - index
  const here = table[index] ?? 0.7
  return here + ((table[(index + 1) % 72] ?? here) - here) * f
}

const fromOklch = (l: number, c: number, hue: number): Rgb => {
  const encoded = (channel: number) => {
    const x = Math.min(1, Math.max(0, channel))
    return x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055
  }
  const [r, g, b] = linearOf(l, c, hue)
  return [encoded(r), encoded(g), encoded(b)]
}

const oklab = (rgb: Rgb): Rgb => {
  const linear = (channel: number) =>
    channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4
  const [r, g, b] = [linear(rgb[0]), linear(rgb[1]), linear(rgb[2])]
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ]
}

const hueOf = (rgb: Rgb): number => {
  const [, a, b] = oklab(rgb)
  return rem1(Math.atan2(b, a) / TAU)
}

const fromHues = (found: ReadonlyArray<number>, seed: number): Palette => {
  const anchor = found[0] ?? 0
  const hues = found.slice(0, 4)
  if (hues.length === 1) {
    const scheme = SCHEMES[seed % SCHEMES.length] ?? [55, 180, -35]
    const way = ((seed >>> 4) & 1) === 0 ? 1 : -1
    for (const degrees of scheme)
      hues.push(rem1(anchor + (way * degrees) / 360))
  }
  while (hues.length < 4) {
    const sorted = [...hues].sort((x, y) => x - y)
    let widest = -1
    let at = 0
    sorted.forEach((hue, index) => {
      const next = sorted[(index + 1) % sorted.length] ?? hue
      let gap = rem1(next - hue)
      if (gap === 0) gap = 1
      if (gap > widest) {
        widest = gap
        at = hue + gap / 2
      }
    })
    hues.push(rem1(at))
  }
  return {
    hues: [hues[0] ?? 0, hues[1] ?? 0, hues[2] ?? 0, hues[3] ?? 0],
    deep: rem1(anchor + DEEP_LEAN * toward(anchor, COOL)),
  }
}

/** Joshify's green and teal, completed: the palette without a cover. */
export const joshifyPalette = (): Palette => fromHues(JOSHIFY.map(hueOf), 0)

/** The palette of a cover's RGBA bytes: the TV's `Palette::of`. */
export const paletteOf = (pixels: Uint8ClampedArray | Uint8Array): Palette => {
  const area = new Array<number>(BUCKETS).fill(0)
  const vivid = new Array<number>(BUCKETS).fill(0)
  const wayX = new Array<number>(BUCKETS).fill(0)
  const wayY = new Array<number>(BUCKETS).fill(0)
  let light = 0
  const count = Math.max(1, pixels.length / 4)
  for (let i = 0; i < pixels.length; i += 4) {
    const [l, a, b] = oklab([
      (pixels[i] ?? 0) / 255,
      (pixels[i + 1] ?? 0) / 255,
      (pixels[i + 2] ?? 0) / 255,
    ])
    light += l
    const chroma = Math.hypot(a, b)
    if (chroma < GREY_CHROMA || l < DARKEST) continue
    const hue = rem1(Math.atan2(b, a) / TAU)
    const bucket = Math.min(BUCKETS - 1, Math.floor(hue * BUCKETS))
    const weight =
      smoothstep(GREY_CHROMA, FULL_CHROMA, chroma) * (0.5 + 2.5 * chroma)
    area[bucket] = (area[bucket] ?? 0) + weight
    vivid[bucket] = (vivid[bucket] ?? 0) + weight * chroma * chroma
    wayX[bucket] = (wayX[bucket] ?? 0) + (a / chroma) * weight
    wayY[bucket] = (wayY[bucket] ?? 0) + (b / chroma) * weight
  }
  const around = (center: number) =>
    [0, 1, 2].map(step => (center + BUCKETS - 1 + step) % BUCKETS)
  const run = (weights: ReadonlyArray<number>, center: number) =>
    around(center).reduce((sum, b) => sum + (weights[b] ?? 0), 0)
  let lead = 0
  for (let b = 1; b < BUCKETS; b++) if (run(area, b) > run(area, lead)) lead = b
  const seed = hash(Math.floor((light / count) * 64) * 64 + lead)
  const total = area.reduce((sum, w) => sum + w, 0)
  if (total < count * COLORED_SHARE) {
    const neon = (NEON[seed % NEON.length] ?? 0) / 360
    return fromHues([neon], seed >>> 8)
  }
  const mean = (center: number) => {
    let x = 0
    let y = 0
    for (const b of around(center)) {
      x += wayX[b] ?? 0
      y += wayY[b] ?? 0
    }
    return rem1(Math.atan2(y, x) / TAU)
  }
  const chosen = [lead]
  const free = (b: number) =>
    chosen.every(c => {
      const d = (b + BUCKETS - c) % BUCKETS
      return Math.min(d, BUCKETS - d) >= APART
    })
  const pick = (weights: ReadonlyArray<number>, share: number) => {
    let best: number | undefined
    const peak = (b: number) =>
      run(weights, b) >= run(weights, (b + 1) % BUCKETS) &&
      run(weights, b) >= run(weights, (b + BUCKETS - 1) % BUCKETS)
    for (let b = 0; b < BUCKETS; b++) {
      if (!free(b) || !peak(b)) continue
      if (best === undefined || run(weights, b) > run(weights, best)) best = b
    }
    return best !== undefined &&
      run(area, best) >= run(area, lead) * share &&
      run(area, best) > 0
      ? best
      : undefined
  }
  const second = pick(area, SECOND_SHARE)
  if (second !== undefined) chosen.push(second)
  const vividest = pick(vivid, VIVID_SHARE)
  if (vividest !== undefined) chosen.push(vividest)
  if (chosen.length < 3) {
    const third = pick(area, SECOND_SHARE)
    if (third !== undefined) chosen.push(third)
  }
  return fromHues(chosen.map(mean), seed >>> 8)
}

/** The colors for this frame of music: the TV's `Palette::paint`. */
export const paint = (palette: Palette, mood: Mood): Painted => {
  const moved = (hue: number) => {
    const turned = hue + mood.turn
    // A few degrees at most (`MINOR_COOL` in look.rs).
    const cool = Math.max(
      -7 / 360,
      Math.min(7 / 360, 0.15 * toward(turned, COOL)),
    )
    return rem1(turned + mood.minor * cool)
  }
  const lighter = 1 - 0.07 * mood.minor + 0.05 * mood.chordChange
  const vividness = 0.9 + 0.1 * Math.min(1, Math.max(0, mood.intensity))
  const color = (hue: number): Rgb => {
    const h = moved(hue)
    const l = Math.min(0.97, targetLightness(h) * lighter)
    return fromOklch(l, maxChroma(l, h) * vividness, h)
  }
  const fixed = ([l, c]: [number, number], hue: number): Rgb => {
    const h = moved(hue)
    return fromOklch(l, Math.min(c, maxChroma(l, h)), h)
  }
  const [a, d, e, f] = [
    color(palette.hues[0]),
    color(palette.hues[1]),
    color(palette.hues[2]),
    color(palette.hues[3]),
  ]
  // The anchor's shades lean toward violet as they deepen.
  const shade = (depth: number, lean: number): Rgb => {
    const moved0 = moved(palette.hues[0])
    const h = rem1(moved0 + lean * toward(moved0, SHADOW))
    const l = targetLightness(h) * lighter * depth
    return fromOklch(l, maxChroma(l, h) * vividness, h)
  }
  const from = (index: number) =>
    rem1((palette.hues[index] ?? 0) - palette.hues[0])
  const order = [1, 2, 3].sort((x, y) => from(x) - from(y))
  const all = [a, d, e, f]
  return {
    anchor: a,
    named: [
      ['uColorA', a],
      ['uColorB', shade(0.8, 0.2)],
      ['uColorC', shade(0.6, 0.45)],
      ['uColorD', d],
      ['uColorE', e],
      ['uColorF', f],
      ['uColorHot', fixed(HOT, palette.hues[0])],
      ['uColorDeep', fixed(DEEP, palette.deep)],
    ],
    ring: [
      a,
      all[order[0] ?? 1] ?? d,
      all[order[1] ?? 2] ?? e,
      all[order[2] ?? 3] ?? f,
    ],
    shift: rem1(0.005 * mood.drive + mood.turn),
  }
}
