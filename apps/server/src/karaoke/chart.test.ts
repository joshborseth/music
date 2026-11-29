import { describe, expect, test } from 'bun:test'

import { Pitch, type Tv } from '@music/shared'

import {
  chartOf,
  fixOctaveSlips,
  linesOf,
  mergeNotes,
  notesOf,
  syllablesOf,
  timeWords,
  tuningOf,
} from './chart.ts'
import {
  type PitchTrack,
  pitchTrack,
  pitchTrackOf,
  pitchTrackText,
} from './track.ts'

const RATE = 44_100
const midiHz = (midi: number) => 440 * 2 ** ((midi - 69) / 12)

/** A sung line as stereo samples: each `[midi, seconds]` a tone with harmonics, NaN a rest. */
const sing = (
  parts: ReadonlyArray<readonly [number, number]>,
): { left: Float32Array; right: Float32Array } => {
  const total = Math.round(
    parts.reduce((sum, [, seconds]) => sum + seconds, 0) * RATE,
  )
  const left = new Float32Array(total)
  let at = 0
  let phase = 0
  for (const [midi, seconds] of parts) {
    const count = Math.round(seconds * RATE)
    for (let i = 0; i < count; i++) {
      if (!Number.isNaN(midi)) {
        phase += (2 * Math.PI * midiHz(midi)) / RATE
        left[at + i] =
          0.3 * Math.sin(phase) +
          0.15 * Math.sin(2 * phase) +
          0.07 * Math.sin(3 * phase)
      }
    }
    at += count
  }
  return { left, right: left.slice() }
}

const note = (
  startSeconds: number,
  endSeconds: number,
  midi: number,
): Tv.TvKaraokeNote => ({
  startSeconds,
  endSeconds,
  midi,
})

describe('the pitch tracker', () => {
  test("hears a tone at its pitch, across a voice's range", () => {
    for (const midi of [40, 57, 69, 81]) {
      const rate = 11_025
      const tracker = Pitch.makePitchTracker(rate)
      const samples = Float32Array.from({ length: tracker.span + 10 }, (_, i) =>
        Math.sin((2 * Math.PI * midiHz(midi) * i) / rate),
      )
      const heard = tracker.estimate(samples, 0)
      expect(Math.abs(heard.midi - midi)).toBeLessThan(0.05)
      expect(heard.clarity).toBeGreaterThan(0.9)
    }
  })

  test('hears no pitch in noise or silence', () => {
    const tracker = Pitch.makePitchTracker(11_025)
    let state = 1
    const noise = Float32Array.from({ length: tracker.span }, () => {
      state = (state * 16_807) % 2_147_483_647
      return state / 2_147_483_647 - 0.5
    })
    expect(tracker.estimate(noise, 0).midi).toBeNaN()
    expect(tracker.estimate(new Float32Array(tracker.span), 0).midi).toBeNaN()
    expect(tracker.estimate(noise, 1).midi).toBeNaN()
  })

  test('semitonesOff counts in the nearest octave', () => {
    expect(Pitch.semitonesOff(60, 60)).toBe(0)
    expect(Pitch.semitonesOff(72.5, 60)).toBeCloseTo(0.5)
    expect(Pitch.semitonesOff(49, 60)).toBe(1)
    expect(Pitch.semitonesOff(66, 60)).toBe(6)
  })
})

describe('the pitch track and its notes', () => {
  test('a sung line comes out as its notes, at their times', () => {
    const song = sing([
      [Number.NaN, 0.5],
      [57, 0.6],
      [60, 0.4],
      [Number.NaN, 0.3],
      [64, 0.8],
      [Number.NaN, 0.4],
    ])
    const track = pitchTrack(song.left, song.right, RATE)
    expect(track.frameRate).toBeCloseTo(100.2, 1)
    const notes = notesOf(track)
    expect(notes.map(found => Math.round(found.midi))).toEqual([57, 60, 64])
    expect(notes[0]?.startSeconds).toBeCloseTo(0.5, 1)
    expect(notes[1]?.startSeconds).toBeCloseTo(1.1, 1)
    expect(notes[2]?.startSeconds).toBeCloseTo(1.8, 1)
    expect(notes[2]?.endSeconds).toBeCloseTo(2.6, 1)
  })

  test('pitch.json keeps the track to a hundredth of a semitone', () => {
    const track: PitchTrack = {
      frameRate: 100,
      midi: Float32Array.from([60.123, Number.NaN, 61]),
      rms: Float32Array.from([0.01, 0, 0.5]),
    }
    const back = pitchTrackOf(pitchTrackText(track))
    expect(back?.frameRate).toBe(100)
    expect(back?.midi[0]).toBeCloseTo(60.12, 2)
    expect(back?.midi[1]).toBeNaN()
    expect(back?.rms[2]).toBeCloseTo(0.5, 5)
    expect(pitchTrackOf('nonsense')).toBeUndefined()
  })

  test('a short octave slip moves back; a held leap stays', () => {
    const slipped = fixOctaveSlips([
      note(0, 0.5, 60),
      note(0.5, 0.6, 74),
      note(0.6, 1, 62),
    ])
    expect(slipped[1]?.midi).toBe(62)
    const held = fixOctaveSlips([
      note(0, 0.5, 60),
      note(0.5, 1.5, 74),
      note(1.5, 2, 62),
    ])
    expect(held[1]?.midi).toBe(74)
  })

  test('mergeNotes joins close notes of one pitch, weighted by length', () => {
    const merged = mergeNotes([
      note(0, 0.3, 60),
      note(0.32, 0.42, 60.3),
      note(0.8, 1, 60),
    ])
    expect(merged).toHaveLength(2)
    expect(merged[0]?.endSeconds).toBe(0.42)
    expect(merged[0]?.midi).toBeCloseTo(60.075, 3)
  })

  test('tuningOf finds how far from concert pitch the notes sit', () => {
    expect(tuningOf([note(0, 1, 60.2), note(1, 2, 64.2)])).toBeCloseTo(0.2, 5)
    expect(tuningOf([note(0, 1, 59.6), note(1, 2, 61.6)])).toBeCloseTo(-0.4, 5)
    expect(tuningOf([])).toBe(0)
  })
})

describe('timing the words', () => {
  test('syllablesOf counts vowel groups, at least one', () => {
    expect(syllablesOf('everything')).toBe(4)
    expect(syllablesOf('love')).toBe(2)
    expect(syllablesOf('rhythm')).toBe(1)
    expect(syllablesOf('I')).toBe(1)
  })

  test('words snap onto the notes they fall on, in order', () => {
    // A syllable each, so each word gets a third of the singing.
    const notes = [
      note(10, 10.5, 60),
      note(10.55, 11.2, 62),
      note(11.3, 11.9, 64),
    ]
    const words = timeWords(['I', 'sing', 'loud'], 10, 13, notes)
    expect(words.map(word => word.startSeconds)).toEqual([10, 10.55, 11.3])
    expect(words.map(word => word.endSeconds)).toEqual([10.55, 11.3, 11.9])
    // Two syllables take twice the singing.
    const longer = timeWords(['I', 'never'], 10, 13, [note(10, 11.2, 60)])
    expect(longer[1]?.startSeconds).toBeCloseTo(10.4)
  })

  test('a line with no singing found spreads its words over its time', () => {
    const words = timeWords(['cat', 'dog'], 5, 9, [])
    expect(words[0]?.startSeconds).toBe(5)
    expect(words[1]?.startSeconds).toBeCloseTo(5.3)
    expect(words[1]?.endSeconds).toBeCloseTo(5.6)
  })

  test('linesOf keeps word times LRCLIB gives, and skips empty lines', () => {
    const lines = linesOf(
      [
        {
          startSeconds: 1,
          text: 'Never gonna',
          words: [
            { startSeconds: 1, text: 'Never ' },
            { startSeconds: 1.6, text: 'gonna' },
          ],
        },
        { startSeconds: 3, text: '', words: [] },
        { startSeconds: 4, text: 'give you up', words: [] },
      ],
      [note(1, 2.2, 60), note(4, 4.4, 62), note(4.5, 5, 64), note(5.1, 6, 65)],
      20,
    )
    expect(lines).toHaveLength(2)
    expect(lines[0]?.words).toEqual([
      { startSeconds: 1, endSeconds: 1.6, text: 'Never' },
      { startSeconds: 1.6, endSeconds: 2.2, text: 'gonna' },
    ])
    expect(lines[1]?.words.map(word => word.text)).toEqual([
      'give',
      'you',
      'up',
    ])
    expect(lines[1]?.endSeconds).toBe(6)
  })

  test('a song without timed lyrics still gets its notes', () => {
    const song = sing([
      [Number.NaN, 0.3],
      [62, 0.5],
      [Number.NaN, 0.3],
    ])
    const chart = chartOf(
      'abcdefghijk',
      pitchTrack(song.left, song.right, RATE),
      null,
    )
    expect(chart.lines).toEqual([])
    expect(chart.notes).toHaveLength(1)
    expect(chart.low).toBeCloseTo(62, 0)
    expect(chart.high).toBeCloseTo(62, 0)
  })
})
