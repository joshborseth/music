import { describe, expect, test } from 'bun:test'

import { SAMPLE_RATE } from './analyze.ts'
import { findHits, hitUnder, shotNear } from './shots.ts'

/** Bursts of decaying noise at `times` (each `gain` loud) over a quiet hum. */
const clicks = (
  seconds: number,
  times: ReadonlyArray<readonly [number, number]>,
): Float32Array => {
  const samples = Float32Array.from(
    { length: Math.round(seconds * SAMPLE_RATE) },
    (_, i) => 0.01 * Math.sin(i * 0.1),
  )
  let state = 1
  for (const [at, gain] of times) {
    const start = Math.round(at * SAMPLE_RATE)
    for (let i = 0; i < 200; i++) {
      state = (Math.imul(state, 1664525) + 1013904223) >>> 0
      const noise = state / 2 ** 32 - 0.5
      samples[start + i] =
        (samples[start + i] ?? 0) + gain * noise * Math.exp(-i / 40)
    }
  }
  return samples
}

describe('hits', () => {
  test('are timed to a couple of milliseconds', () => {
    const times = [0.5, 1.234, 2.0071, 3.3]
    const hits = findHits(
      clicks(
        4,
        times.map(at => [at, 1] as const),
      ),
      SAMPLE_RATE,
    )
    for (const at of times) {
      const nearest = hits.reduce((best, hit) =>
        Math.abs(hit.at - at) < Math.abs(best.at - at) ? hit : best,
      )
      expect(Math.abs(nearest.at - at)).toBeLessThan(0.002)
    }
  })

  test('a moment moves to a crash just off the grid, not to a groove', () => {
    // A faint hit on the grid's tick, a crash a little after it; then a
    // groove's hit on the tick and one a little louder just after.
    const hits = findHits(
      clicks(4, [
        [1, 0.02],
        [1.1, 1],
        [2, 0.5],
        [2.1, 0.7],
      ]),
      SAMPLE_RATE,
    )
    expect(Math.abs(shotNear(hits, 1, 0.15, 0.035) - 1.1)).toBeLessThan(0.002)
    expect(Math.abs(shotNear(hits, 2, 0.15, 0.035) - 2)).toBeLessThan(0.002)
    // Nothing near: the moment stays.
    expect(shotNear(hits, 3.2, 0.2, 0.035)).toBe(3.2)
    // A beat keeps to the hit under it.
    expect(Math.abs(hitUnder(hits, 1.01, 0.035) - 1)).toBeLessThan(0.002)
    expect(Math.abs(hitUnder(hits, 2.02, 0.035) - 2)).toBeLessThan(0.002)
  })
})
