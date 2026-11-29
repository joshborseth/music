import { describe, expect, test } from 'vitest'

import { makeBatch, makeListener, noteName } from './listen'

const tone = (hz: number, rate: number, length: number, amplitude = 0.2) =>
  Float32Array.from(
    { length },
    (_, i) =>
      amplitude * Math.sin((2 * Math.PI * hz * i) / rate) +
      amplitude * 0.4 * Math.sin((4 * Math.PI * hz * i) / rate),
  )

describe('the phone mic', () => {
  test('hears a sung note at its pitch, at the usual mic rates', () => {
    for (const rate of [44_100, 48_000]) {
      const listener = makeListener(rate)
      const reading = listener.listen(tone(220, rate, 4096))
      expect(reading.midi).not.toBeNull()
      expect(Math.abs((reading.midi ?? 0) - 57)).toBeLessThan(0.1)
      expect(reading.level).toBeGreaterThan(0.5)
    }
  })

  test('the room quiet is no singing, and a quiet hum over a loud room is none either', () => {
    const listener = makeListener(48_000)
    expect(listener.listen(new Float32Array(4096)).midi).toBeNull()
    const loud = makeListener(48_000)
    // The room has been loud for a while: a hum at that level isn't singing.
    for (let i = 0; i < 20; i++) loud.listen(tone(110, 48_000, 4096, 0.05))
    expect(loud.listen(tone(220, 48_000, 4096, 0.05)).midi).toBeNull()
    expect(loud.listen(tone(220, 48_000, 4096, 0.4)).midi).not.toBeNull()
  })

  test('a short buffer gives nothing', () => {
    const listener = makeListener(48_000)
    expect(listener.listen(new Float32Array(100))).toEqual({
      midi: null,
      level: 0,
    })
    expect(listener.samplesNeeded).toBeLessThanOrEqual(4096)
  })

  test('a batch stamps each reading with how long before sending it was heard', () => {
    const batch = makeBatch()
    batch.add({ midi: 60.123, level: 0.5 }, 1000)
    batch.add({ midi: null, level: 0.01 }, 1030)
    expect(batch.take(1100)).toEqual([
      [100, 60.123, 0.5],
      [70, null, 0.01],
    ])
    expect(batch.take(1200)).toEqual([])
  })

  test('noteName names the nearest note', () => {
    expect(noteName(69)).toBe('A4')
    expect(noteName(60.4)).toBe('C4')
    expect(noteName(61)).toBe('C♯4')
  })
})
