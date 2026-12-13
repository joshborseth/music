/*
 * The cover's palette, as the TV's `look.rs` makes it: real cover swatches
 * extracted in OKLCH (including true silver/chrome/charcoal neutrals on
 * monochrome or sparse-accent covers), with subtle luminance, contrast, and
 * tiny harmony breathing from the music (`paint`). Never invents off-cover
 * neon or complementary hues. Keep in lockstep with `look.rs`
 * (`the_palette_matches_the_lab`).
 */

export type Rgb = [number, number, number]

const TAU = Math.PI * 2
const JOSHIFY: [Rgb, Rgb] = [
  [0.13, 0.83, 0.44],
  [0.15, 0.85, 0.95],
]
const BUCKETS = 36
const GREY_CHROMA = 0.025
const FULL_CHROMA = 0.07
const DARKEST = 0.12
const APART = 4
const SECOND_SHARE = 0.1
const VIVID_SHARE = 0.015
const COLORED_SHARE = 0.008
const NEUTRAL_CHROMA = 0.03
const NEUTRAL_BRIGHT = 0.65
const MAX_NEUTRAL_CHROMA = 0.015
const MAX_TURN = 8 / 360

/** A color in OKLCH: [lightness, chroma, hue in turns]. */
export type Oklch = [number, number, number]

/** Real cover swatches in OKLCH plus deep shadow and hot highlight. */
export interface Palette {
  readonly swatches: [Oklch, Oklch, Oklch, Oklch]
  readonly deep: Oklch
  readonly hot: Oklch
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

const clamp = (x: number, lo: number, hi: number): number =>
  Math.min(hi, Math.max(lo, x))

const smoothstep = (from: number, to: number, x: number): number => {
  const t = clamp((x - from) / (to - from), 0, 1)
  return t * t * (3 - 2 * t)
}

const isGold = (hue: number): boolean => {
  const deg = rem1(hue) * 360
  return deg >= 60 && deg <= 115
}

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

const clampSwatch = (l: number, c: number, hue: number): Oklch => {
  const clampedL = clamp(l, 0.32, 0.93)
  const h = rem1(hue)
  return [clampedL, Math.min(c, maxChroma(clampedL, h)), h]
}

const fromOklch = (l: number, c: number, hue: number): Rgb => {
  const encoded = (channel: number) => {
    const x = clamp(channel, 0, 1)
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

const oklchOf = (rgb: Rgb): Oklch => {
  const [l, a, b] = oklab(rgb)
  return [
    l,
    Math.hypot(a, b),
    a === 0 && b === 0 ? 0 : rem1(Math.atan2(b, a) / TAU),
  ]
}

const fromReal = (
  real: ReadonlyArray<Oklch>,
  neutralShare: number,
  brightNeutralL: number,
  nh: number,
  nc: number,
): Palette => {
  const s0 = real[0] ?? [0.7, 0.15, 0.4]
  const [l0, c0, h0] = s0
  let swatches: [Oklch, Oklch, Oklch, Oklch]
  if (real.length === 1) {
    const hDeep = h0 - (isGold(h0) ? 12 / 360 : 10 / 360)
    if (neutralShare > 0.75) {
      swatches = [
        s0,
        [clamp(brightNeutralL, 0.8, 0.94), Math.min(nc, 0.015), nh],
        [0.58, Math.min(nc, 0.015), nh],
        clampSwatch(clamp(l0 * 0.82, 0.42, 0.76), c0 * 0.92, hDeep),
      ]
    } else if (neutralShare > 0.4) {
      swatches = [
        s0,
        [clamp(brightNeutralL, 0.78, 0.93), Math.min(c0 * 0.12, 0.025), h0],
        clampSwatch(clamp(l0 * 0.72, 0.36, 0.68), c0 * 0.92, hDeep),
        clampSwatch(clamp(l0 * 1.12, 0.72, 0.92), c0 * 0.75, h0 + 8 / 360),
      ]
    } else {
      swatches = [
        s0,
        clampSwatch(clamp(l0 * 1.12, 0.72, 0.91), c0 * 0.8, h0 + 10 / 360),
        clampSwatch(clamp(l0 * 0.74, 0.38, 0.68), c0 * 0.95, hDeep),
        clampSwatch(clamp(l0 * 0.9, 0.54, 0.8), c0 * 0.65, h0 + 4 / 360),
      ]
    }
  } else if (real.length === 2) {
    const s1 = real[1] ?? s0
    const [l1, c1, h1] = s1
    const h1Deep = h1 - (isGold(h1) ? 12 / 360 : 10 / 360)
    swatches = [
      s0,
      s1,
      neutralShare > 0.25
        ? [clamp(brightNeutralL, 0.78, 0.92), 0.018, nh]
        : clampSwatch(clamp(l0 * 1.12, 0.72, 0.91), c0 * 0.78, h0 + 8 / 360),
      clampSwatch(clamp(l1 * 0.74, 0.38, 0.68), c1 * 0.92, h1Deep),
    ]
  } else if (real.length === 3) {
    const s1 = real[1] ?? s0
    const s2 = real[2] ?? s0
    swatches = [
      s0,
      s1,
      s2,
      neutralShare > 0.2
        ? [clamp(brightNeutralL, 0.78, 0.92), 0.018, nh]
        : clampSwatch(clamp(l0 * 1.12, 0.72, 0.91), c0 * 0.78, h0 + 8 / 360),
    ]
  } else {
    swatches = [s0, real[1] ?? s0, real[2] ?? s0, real[3] ?? s0]
  }
  const deepC =
    neutralShare > 0.75 ? Math.min(nc, 0.015) : Math.min(c0 * 0.28, 0.04)
  const deepH = neutralShare > 0.75 ? nh : h0
  // The hot white is the cover's own white where it has one, and only a
  // breath of the anchor where it has none.
  const hot: Oklch =
    neutralShare > 0.2
      ? [0.97, Math.min(nc, 0.008), nh]
      : [0.96, Math.min(c0 * 0.05, 0.008), h0]
  return {
    swatches,
    deep: [0.11, deepC, deepH],
    hot,
  }
}

/** Joshify's green and teal, completed: the palette without a cover. */
export const joshifyPalette = (): Palette =>
  fromReal(JOSHIFY.map(oklchOf), 0, 0.88, 0, 0)

/** The palette of a cover's RGBA bytes: the TV's `Palette::of`. */
export const paletteOf = (pixels: Uint8ClampedArray | Uint8Array): Palette => {
  const area = new Array<number>(BUCKETS).fill(0)
  const vivid = new Array<number>(BUCKETS).fill(0)
  const sumW = new Array<number>(BUCKETS).fill(0)
  const sumL = new Array<number>(BUCKETS).fill(0)
  const sumC = new Array<number>(BUCKETS).fill(0)
  const wayX = new Array<number>(BUCKETS).fill(0)
  const wayY = new Array<number>(BUCKETS).fill(0)
  let neutralCount = 0
  let neutralA = 0
  let neutralB = 0
  let brightSum = 0
  let brightCount = 0
  const count = Math.max(1, pixels.length / 4)
  for (let i = 0; i < pixels.length; i += 4) {
    const [l, a, b] = oklab([
      (pixels[i] ?? 0) / 255,
      (pixels[i + 1] ?? 0) / 255,
      (pixels[i + 2] ?? 0) / 255,
    ])
    const chroma = Math.hypot(a, b)
    if (chroma < NEUTRAL_CHROMA) {
      neutralCount += 1
      neutralA += a
      neutralB += b
      if (l > NEUTRAL_BRIGHT) {
        brightSum += l
        brightCount += 1
      }
    }
    if (chroma < GREY_CHROMA || l < DARKEST) continue
    const hue = rem1(Math.atan2(b, a) / TAU)
    const bucket = Math.min(BUCKETS - 1, Math.floor(hue * BUCKETS))
    const weight =
      smoothstep(GREY_CHROMA, FULL_CHROMA, chroma) * (0.5 + 2.5 * chroma)
    const vividW = weight * chroma * chroma
    area[bucket] = (area[bucket] ?? 0) + weight
    vivid[bucket] = (vivid[bucket] ?? 0) + vividW
    sumW[bucket] = (sumW[bucket] ?? 0) + vividW
    sumL[bucket] = (sumL[bucket] ?? 0) + l * vividW
    sumC[bucket] = (sumC[bucket] ?? 0) + chroma * vividW
    wayX[bucket] = (wayX[bucket] ?? 0) + (a / chroma) * weight
    wayY[bucket] = (wayY[bucket] ?? 0) + (b / chroma) * weight
  }
  const neutralShare = neutralCount / count
  const brightNeutralL = brightCount > 0 ? brightSum / brightCount : 0.88
  const na = neutralCount > 0 ? neutralA / neutralCount : 0
  const nb = neutralCount > 0 ? neutralB / neutralCount : 0
  const ncRaw = Math.hypot(na, nb)
  const nh = ncRaw < 1e-4 ? 0 : rem1(Math.atan2(nb, na) / TAU)
  const nc = Math.min(ncRaw, MAX_NEUTRAL_CHROMA)

  const total = area.reduce((sum, w) => sum + w, 0)
  if (total < count * COLORED_SHARE) {
    return {
      swatches: [
        [0.88, Math.min(nc, 0.012), nh],
        [0.66, Math.min(nc, 0.016), nh],
        [0.42, Math.min(nc, 0.014), nh],
        [0.95, Math.min(nc, 0.008), nh],
      ],
      deep: [0.11, Math.min(nc, 0.01), nh],
      hot: [0.96, Math.min(nc, 0.008), nh],
    }
  }

  const around = (center: number) =>
    [0, 1, 2].map(step => (center + BUCKETS - 1 + step) % BUCKETS)
  const run = (weights: ReadonlyArray<number>, center: number) =>
    around(center).reduce((sum, b) => sum + (weights[b] ?? 0), 0)
  let lead = 0
  for (let b = 1; b < BUCKETS; b++) if (run(area, b) > run(area, lead)) lead = b

  const cluster = (center: number): Oklch => {
    let w = 0
    let lSum = 0
    let cSum = 0
    let x = 0
    let y = 0
    for (const b of around(center)) {
      w += sumW[b] ?? 0
      lSum += sumL[b] ?? 0
      cSum += sumC[b] ?? 0
      x += wayX[b] ?? 0
      y += wayY[b] ?? 0
    }
    const denom = Math.max(w, 1e-6)
    const covL = lSum / denom
    const covC = cSum / denom
    const covH = rem1(Math.atan2(y, x) / TAU)
    const l = clamp(covL, 0.45, 0.86)
    const refL = clamp(covL, 0.32, 0.9)
    const relC = clamp(covC / Math.max(maxChroma(refL, covH), 0.02), 0, 1)
    const c = maxChroma(l, covH) * clamp(relC ** 0.72, 0.2, 0.95)
    return [l, c, covH]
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
  if (chosen.length < 4) {
    const fourth = pick(area, SECOND_SHARE) ?? pick(vivid, VIVID_SHARE)
    if (fourth !== undefined) chosen.push(fourth)
  }
  return fromReal(chosen.map(cluster), neutralShare, brightNeutralL, nh, nc)
}

/** The colors for this frame of music: the TV's `Palette::paint`. */
export const paint = (palette: Palette, mood: Mood): Painted => {
  const turn = clamp(mood.turn, -MAX_TURN, MAX_TURN)
  // Lightness and chroma move with the music, never the hue: a few
  // degrees turn a crimson cover hot pink.
  const moved = (hue: number) => rem1(hue)
  const lighter = 1 - 0.06 * mood.minor + 0.06 * mood.chordChange
  const chromaScale = 0.92 + 0.1 * clamp(mood.intensity, 0, 1)
  const paintSwatch = ([l, c, h]: Oklch): Rgb => {
    const hue = moved(h)
    const outL = clamp(l * lighter, 0.05, 0.97)
    const outC =
      c <= 0.025 ? c : Math.min(c * chromaScale, maxChroma(outL, hue))
    return fromOklch(outL, outC, hue)
  }
  const fixed = ([l, c, h]: Oklch): Rgb => {
    const hue = moved(h)
    return fromOklch(l, Math.min(c, maxChroma(l, hue)), hue)
  }
  const [a, d, e, f] = [
    paintSwatch(palette.swatches[0]),
    paintSwatch(palette.swatches[1]),
    paintSwatch(palette.swatches[2]),
    paintSwatch(palette.swatches[3]),
  ]
  const shade = (depth: number, goldShift: number): Rgb => {
    const [l0, c0, h0] = palette.swatches[0]
    const shift = isGold(h0) ? goldShift : 0
    const hue = moved(h0 + shift)
    const outL = clamp(l0 * lighter * depth, 0.08, 0.95)
    const outC =
      c0 <= 0.025
        ? c0
        : Math.min(
            c0 * chromaScale * (0.85 + 0.15 * depth),
            maxChroma(outL, hue),
          )
    return fromOklch(outL, outC, hue)
  }
  const from = (index: number) =>
    rem1((palette.swatches[index]?.[2] ?? 0) - palette.swatches[0][2])
  const order = [1, 2, 3].sort((x, y) => from(x) - from(y))
  const all = [a, d, e, f]
  return {
    anchor: a,
    named: [
      ['uColorA', a],
      ['uColorB', shade(0.78, -8 / 360)],
      ['uColorC', shade(0.56, -15 / 360)],
      ['uColorD', d],
      ['uColorE', e],
      ['uColorF', f],
      ['uColorHot', fixed(palette.hot)],
      ['uColorDeep', fixed(palette.deep)],
    ],
    ring: [
      a,
      all[order[0] ?? 1] ?? d,
      all[order[1] ?? 2] ?? e,
      all[order[2] ?? 3] ?? f,
    ],
    shift: rem1(0.005 * mood.drive + turn),
  }
}
