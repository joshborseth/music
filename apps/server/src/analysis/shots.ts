import type { Tv } from '@music/shared'

import { makeRealFft } from './fft.ts'

/*
 * The music's own hits, timed to a couple of milliseconds: where a kick, a
 * snare, a stab, or a crash starts. The spectrogram the rest of the
 * analysis reads puts a frame every 23 ms, too coarse to cut on, so this is
 * a spectral flux of its own: a short window (256 samples, 11.6 ms) every
 * 64 samples (2.9 ms), each bin's rise in log magnitude over one hop,
 * summed. Its peaks are the hits, timed to within a couple of ms of a
 * click.
 *
 * Each hit is weighed against the second around it: a stab, an impact, a
 * crash, or the first hit of a new part stands out far (a shot); the
 * steady kick and off-beat of a groove stand out a little; a ripple on a
 * held note not at all (no hit). The TV's changes of scene and landings
 * cut on these (`onTheHits`): each moment the analysis places on the beat
 * grid (a downbeat, a section's start, a drop, a build's landing, the
 * music coming back after a stop) moves to the shot within a sixteenth
 * of it, and every beat to the hit it sits on, so a change lands on
 * the music's shot, not on the grid's tick beside it.
 */

const WINDOW = 256
const HOP = 64
/** The flux is each bin's rise over this many hops. */
const LAG = 1
/** How long before a hit its flux peaks, in seconds. */
const FLUX_LEAD = 0.0034
/** A peak is the highest point this many seconds each side. */
const PEAK_SPAN = 0.025
/** How far each side a hit is weighed against the music around it. */
const CONTEXT_SECONDS = 1
/**
 * A peak is a hit when it stands this far out from the second around it,
 * in standard deviations (ripples on a held note aren't hits), and a shot
 * when it stands this far out: a stab, an impact, a crash, the first hit
 * of a new part, as the accents do (`accentFrames`).
 */
const HIT_STANDOUT = 1
const SHOT_STANDOUT = 2.5
/** How much farther out a shot off the grid must stand than the hit on it. */
const OFF_GRID = 2

export interface Hit {
  /** Seconds. */
  readonly at: number
  readonly strength: number
  /** How far it stands out from the second around it. */
  readonly standout: number
}

/** The song's hits, in order. */
export const findHits = (
  samples: Float32Array,
  sampleRate: number,
): ReadonlyArray<Hit> => {
  const fft = makeRealFft(WINDOW)
  const bins = WINDOW / 2 + 1
  const frames = Math.floor(samples.length / HOP)
  const window = Float64Array.from(
    { length: WINDOW },
    (_, n) => 0.5 - 0.5 * Math.cos((2 * Math.PI * n) / (WINDOW - 1)),
  )
  const frame = new Float64Array(WINDOW)
  const power = new Float64Array(bins)
  const history = Array.from({ length: LAG + 1 }, () => new Float64Array(bins))
  const flux = new Float32Array(frames)
  for (let t = 0; t < frames; t++) {
    // Centered on the hop's own sample.
    const start = t * HOP - WINDOW / 2
    for (let n = 0; n < WINDOW; n++) {
      const i = start + n
      frame[n] =
        i >= 0 && i < samples.length ? (samples[i] ?? 0) * (window[n] ?? 0) : 0
    }
    fft.powerSpectrum(frame, power)
    const now = history[t % (LAG + 1)] ?? new Float64Array(bins)
    const before = history[(t + 1) % (LAG + 1)] ?? now
    let sum = 0
    for (let bin = 1; bin < bins; bin++) {
      const value = Math.log1p(100 * Math.sqrt(power[bin] ?? 0))
      if (t >= LAG) sum += Math.max(0, value - (before[bin] ?? 0))
      now[bin] = value
    }
    flux[t] = sum / bins
  }
  const rate = sampleRate / HOP
  // The flux of a hit peaks while the hit is still in the window's leading
  // half, a few milliseconds before it (measured on clicks).
  const bias = -FLUX_LEAD
  const span = Math.round(PEAK_SPAN * rate)
  const peaks: Array<{ at: number; strength: number }> = []
  for (let t = span; t < frames - span; t++) {
    const value = flux[t] ?? 0
    if (value <= 0) continue
    let highest = true
    for (let k = -span; k <= span && highest; k++) {
      const other = flux[t + k] ?? 0
      if (other > value || (other === value && k < 0)) highest = false
    }
    if (highest) peaks.push({ at: t / rate - bias, strength: value })
  }
  // How far each stands out from the second around it, in standard
  // deviations of the flux there: a stab or a crash stands out, the kick
  // and hat of a steady groove much less, a ripple not at all.
  const reach = Math.round(CONTEXT_SECONDS * rate)
  const sums = new Float64Array(frames + 1)
  const squares = new Float64Array(frames + 1)
  flux.forEach((value, t) => {
    sums[t + 1] = (sums[t] ?? 0) + value
    squares[t + 1] = (squares[t] ?? 0) + value * value
  })
  return peaks.flatMap(peak => {
    const t = Math.round((peak.at - bias) * rate)
    const from = Math.max(0, t - reach)
    const to = Math.min(frames, t + reach + 1)
    const n = Math.max(1, to - from)
    const mean = ((sums[to] ?? 0) - (sums[from] ?? 0)) / n
    const variance =
      ((squares[to] ?? 0) - (squares[from] ?? 0)) / n - mean * mean
    const standout =
      (peak.strength - mean) / Math.sqrt(Math.max(variance, 1e-12))
    return standout >= HIT_STANDOUT ? [{ ...peak, standout }] : []
  })
}

/** The index of the first hit at or after `seconds`. */
const firstFrom = (hits: ReadonlyArray<Hit>, seconds: number): number => {
  let low = 0
  let high = hits.length
  while (low < high) {
    const middle = (low + high) >> 1
    if ((hits[middle]?.at ?? 0) < seconds) low = middle + 1
    else high = middle
  }
  return low
}

/** The hits within `reach` seconds of `seconds`. */
const hitsNear = (
  hits: ReadonlyArray<Hit>,
  seconds: number,
  reach: number,
): ReadonlyArray<Hit> => {
  const out: Array<Hit> = []
  for (let i = firstFrom(hits, seconds - reach); i < hits.length; i++) {
    const hit = hits[i]
    if (hit === undefined || hit.at > seconds + reach) break
    out.push(hit)
  }
  return out
}

/** The hit that stands out most within `reach` seconds of `seconds`. */
const mostStriking = (
  hits: ReadonlyArray<Hit>,
  seconds: number,
  reach: number,
): Hit | undefined =>
  hitsNear(hits, seconds, reach).reduce<Hit | undefined>(
    (best, hit) =>
      best === undefined || hit.standout > best.standout ? hit : best,
    undefined,
  )

/**
 * The hit a beat sits on: the one that stands out most within `reach`
 * seconds, or the beat itself when there is none.
 */
export const hitUnder = (
  hits: ReadonlyArray<Hit>,
  seconds: number,
  reach: number,
): number => mostStriking(hits, seconds, reach)?.at ?? seconds

/**
 * The shot for a moment placed at `seconds`: the hit under it (`hitUnder`,
 * within `under`), unless a hit within `reach` seconds stands out as a
 * shot at least `OFF_GRID` times as far, a nearer one winning over one a
 * little more striking farther off (one at the edge of the reach counts
 * 30% less). Off the grid only a real stab or crash wins: in a groove,
 * the hit on the beat is the shot.
 */
export const shotNear = (
  hits: ReadonlyArray<Hit>,
  seconds: number,
  reach: number,
  under: number,
): number => {
  const onGrid = mostStriking(hits, seconds, under)
  let best: Hit | undefined
  let bestScore = 0
  for (const hit of hitsNear(hits, seconds, reach)) {
    if (hit.standout < SHOT_STANDOUT) continue
    const off = (hit.at - seconds) / reach
    const score = hit.standout * (1 - 0.3 * off * off)
    if (score > bestScore) {
      bestScore = score
      best = hit
    }
  }
  if (best !== undefined && bestScore >= OFF_GRID * (onGrid?.standout ?? 0))
    return best.at
  return onGrid?.at ?? seconds
}

/** A beat's hit is looked for this far each side, in seconds. */
const UNDER_SECONDS = 0.035
/**
 * A moment's shot is looked for this share of a beat each side (a
 * sixteenth), but at least and at most this many seconds: near enough to
 * be the same moment, never the next eighth.
 */
const SHOT_BEATS = 0.25
const SHOT_SECONDS = [0.06, 0.15] as const

const round3 = (value: number): number => Math.round(value * 1000) / 1000

/**
 * The analysis with its moments on the music's hits (`findHits`). Every
 * beat, and every kick, snare, hi-hat, and accent, moves to the hit under
 * it: the analysis finds them on frames 23 ms apart, and the onset there
 * peaks a little after the hit. Every moment a change of scene or a
 * landing cuts on (each downbeat, each section's start and end, each drop,
 * the music coming back after a stop, and the choreography's landings,
 * builds, breaths, strobes, climax, and transitions) moves to its shot
 * (`shotNear`): the hit on it, or a stab or crash that stands out far
 * more within a sixteenth of it. The same time always moves to the same
 * shot, so a section's start
 * and the downbeat it starts on, or a drop and the build landing on it,
 * stay one moment.
 */
export const onTheHits = (
  analysis: Tv.TvAnalysis,
  hits: ReadonlyArray<Hit>,
): Tv.TvAnalysis => {
  const beat = 60 / Math.max(1, analysis.tempo)
  const reach = Math.min(
    SHOT_SECONDS[1],
    Math.max(SHOT_SECONDS[0], SHOT_BEATS * beat),
  )
  const under = (seconds: number) =>
    round3(hitUnder(hits, seconds, UNDER_SECONDS))
  const shots = new Map<number, number>()
  const shot = (seconds: number): number => {
    const known = shots.get(seconds)
    if (known !== undefined) return known
    const moved = round3(shotNear(hits, seconds, reach, UNDER_SECONDS))
    shots.set(seconds, moved)
    return moved
  }
  const span = (value: Tv.TvSpan): Tv.TvSpan => ({
    startSeconds: shot(value.startSeconds),
    endSeconds: shot(value.endSeconds),
  })
  const inOrder = (times: ReadonlyArray<number>) =>
    [...new Set(times)].sort((a, b) => a - b)
  const last = analysis.sections.length - 1
  const { choreography } = analysis
  return {
    ...analysis,
    beats: inOrder(analysis.beats.map(under)),
    downbeats: inOrder(analysis.downbeats.map(shot)),
    sections: analysis.sections.map((section, i) => ({
      ...section,
      startSeconds: i === 0 ? section.startSeconds : shot(section.startSeconds),
      endSeconds: i === last ? section.endSeconds : shot(section.endSeconds),
    })),
    drops: analysis.drops.map(shot),
    accents: inOrder(analysis.accents.map(under)),
    kicks: inOrder(analysis.kicks.map(under)),
    snares: inOrder(analysis.snares.map(under)),
    hats: inOrder(analysis.hats.map(under)),
    // A stop starts where the sound dies, which is no hit; it ends where
    // the music comes back, which is one.
    stops: analysis.stops.map(stop => ({
      startSeconds: stop.startSeconds,
      endSeconds: shot(stop.endSeconds),
    })),
    choreography: {
      climax:
        choreography.climax === null
          ? null
          : {
              startSeconds: shot(choreography.climax.startSeconds),
              endSeconds: shot(choreography.climax.endSeconds),
              landSeconds: shot(choreography.climax.landSeconds),
            },
      builds: choreography.builds.map(build => ({
        ...build,
        startSeconds: shot(build.startSeconds),
        landSeconds: shot(build.landSeconds),
      })),
      breaths: choreography.breaths.map(breath => ({
        startSeconds: breath.startSeconds,
        endSeconds: shot(breath.endSeconds),
      })),
      strobes: choreography.strobes.map(span),
      transitions: choreography.transitions.map(transition => ({
        ...transition,
        atSeconds: shot(transition.atSeconds),
      })),
    },
  }
}
