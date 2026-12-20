import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { Effect, Fiber, Option } from 'effect'

import type { LyricLine } from '@music/shared'

import { SURE, alignLines, spelled } from './align.ts'
import { type TimedWords, makeWordTimesCache } from './cache.ts'
import { makeFourier } from './fourier.ts'
import {
  type ListenToSong,
  WordTimesError,
  makeWordTimes,
  withWords,
} from './service.ts'
import {
  BLANK,
  FRAME,
  GAP,
  LETTERS,
  LETTER_COUNT,
  hearSong,
  normalized,
} from './speech.ts'
import {
  BINS,
  FRAMES,
  SAMPLE_RATE,
  SEGMENT,
  STRIDE,
  voiceOfSong,
} from './vocals.ts'

const line = (startSeconds: number, text: string): LyricLine => ({
  startSeconds,
  text,
  words: [],
})

describe('taking the voice out', () => {
  test('the transform goes there and back', () => {
    const size = 64
    const { forward, inverse } = makeFourier(size)
    const re = Float64Array.from({ length: size }, (_, i) => Math.sin(i * i))
    const im = Float64Array.from({ length: size }, (_, i) => Math.cos(3 * i))
    const [first, second] = [re.slice(), im.slice()]
    forward(re, im)
    // The first bin is the sum.
    expect(re[0]).toBeCloseTo(
      first.reduce((a, b) => a + b, 0),
      9,
    )
    inverse(re, im)
    first.forEach((value, i) => expect(re[i]).toBeCloseTo(value, 9))
    second.forEach((value, i) => expect(im[i]).toBeCloseTo(value, 9))
  })

  test('a model that calls all of it the voice gives the song back', async () => {
    const seconds = 14
    const total = seconds * SAMPLE_RATE
    const stereo = new Float32Array(2 * total)
    for (let i = 0; i < total; i++) {
      const tone = Math.sin((2 * Math.PI * 440 * i) / SAMPLE_RATE)
      stereo[2 * i] = 0.5 * tone
      stereo[2 * i + 1] = 0.1 * tone
    }
    const part = 4 * BINS * FRAMES
    let runs = 0
    const voice = await voiceOfSong(
      stereo,
      () => true,
      async input => {
        runs += 1
        // Half in samples, half in the spectrum: the two add up.
        const samples = new Float32Array(4 * 2 * SEGMENT)
        samples.set(
          input.samples.map(sample => sample / 2),
          3 * 2 * SEGMENT,
        )
        const spectrum = new Float32Array(4 * part)
        spectrum.set(
          input.spectrum.map(value => value / 2),
          3 * part,
        )
        return { samples, spectrum }
      },
    )
    expect(runs).toBe(Math.ceil(total / STRIDE))
    let worst = 0
    // The model leaves out the frames half past each end of a segment.
    for (let i = 4096; i < total - 4096; i += 7) {
      const mono = ((stereo[2 * i] ?? 0) + (stereo[2 * i + 1] ?? 0)) / 2
      worst = Math.max(worst, Math.abs((voice[i] ?? 0) - mono))
    }
    expect(worst).toBeLessThan(0.005)
  })

  test('where nobody sings is not listened to', async () => {
    const asked: Array<number> = []
    const voice = await voiceOfSong(
      new Float32Array(2 * 20 * SAMPLE_RATE).fill(0.1),
      from => {
        asked.push(Math.round(from))
        return false
      },
      () => Promise.reject(new Error('not asked for')),
    )
    expect(asked).toEqual([0, 6, 12, 18])
    expect(voice.every(sample => sample === 0)).toBe(true)
  })
})

describe('hearing letters', () => {
  test('samples come to no mean and one deviation', () => {
    const samples = normalized(new Float32Array([1, 3, 1, 3]))
    ;[-1, 1, -1, 1].forEach((value, i) =>
      expect(samples[i]).toBeCloseTo(value, 4),
    )
  })

  test('every frame is heard once, with some on either side', async () => {
    const frames = 1000
    const voice = Float32Array.from({ length: frames * FRAME }, (_, i) =>
      Math.sin(i),
    )
    const lengths: Array<number> = []
    const heard = await hearSong(voice, async samples => {
      lengths.push(Math.round(samples.length / FRAME))
      const scores = new Float32Array(
        Math.floor(samples.length / FRAME) * LETTER_COUNT,
      )
      for (let i = GAP; i < scores.length; i += LETTER_COUNT) scores[i] = 5
      return scores
    })
    expect(lengths).toEqual([900, 300])
    expect(heard.length).toBe(frames * LETTER_COUNT)
    for (const frame of [0, 799, 800, 999]) {
      const row = heard.subarray(
        frame * LETTER_COUNT,
        (frame + 1) * LETTER_COUNT,
      )
      // Chances, so they add up to one.
      expect(row.reduce((sum, value) => sum + Math.exp(value), 0)).toBeCloseTo(
        1,
        4,
      )
      expect(row[GAP]).toBeGreaterThan(row[BLANK] ?? 0)
    }
  })
})

/** What would be heard of words sung at these times, a letter a frame or two. */
const sung = (
  seconds: number,
  words: ReadonlyArray<readonly [number, string]>,
): Float32Array => {
  const frames = seconds * 50
  const heard = new Float32Array(frames * LETTER_COUNT).fill(-9)
  for (let frame = 0; frame < frames; frame++) {
    heard[frame * LETTER_COUNT + BLANK] = -0.05
  }
  for (const [start, word] of words) {
    ;[...word.toUpperCase()].forEach((letter, place) => {
      const at = (Math.round(start * 50) + place * 3) * LETTER_COUNT
      heard[at + BLANK] = -5
      heard[at + LETTERS.indexOf(letter)] = -0.1
    })
  }
  return heard
}

describe('finding the words', () => {
  test('words are spelled in the letters the model knows', () => {
    const letters = (word: string) =>
      spelled(word)
        ?.map(letter => LETTERS[letter])
        .join('') ?? null
    expect(letters('Don’t, ')).toBe("DON'T")
    expect(letters('Café')).toBe('CAFE')
    expect(letters('—')).toBe('')
    // Sung, but who knows how.
    expect(letters('29')).toBeNull()
    expect(letters('Москва')).toBeNull()
  })

  test('each word is put where it is heard', () => {
    const heard = sung(20, [
      [2.1, 'hello'],
      [3.4, 'there'],
      // Nobody wrote this one down.
      [6, 'yeah'],
      [9.2, 'good'],
      [9.9, 'bye'],
    ])
    const [first, pause, second] = alignLines(heard, [
      line(2, 'Hello — there'),
      line(5, ''),
      line(9.5, 'Good-bye'),
    ])
    expect(pause).toBeNull()
    expect(first?.words.map(word => word.text)).toEqual([
      'Hello ',
      '— ',
      'there',
    ])
    expect(first?.words[0]?.startSeconds).toBeCloseTo(2.065, 2)
    expect(first?.words[1]?.startSeconds).toBeCloseTo(2.065, 2)
    expect(first?.words[2]?.startSeconds).toBeCloseTo(3.365, 2)
    expect(second?.words[0]?.startSeconds).toBeCloseTo(9.165, 2)
    expect(first?.score).toBeGreaterThan(SURE)
  })

  test('a line that isn’t in there is not sure', () => {
    const heard = sung(12, [[2, 'hello']])
    const [first, second] = alignLines(heard, [
      line(2, 'Hello'),
      line(6, 'Something else'),
    ])
    expect(first?.score).toBeGreaterThan(SURE)
    expect(second?.score).toBeLessThan(SURE)
  })

  test('a line with a number keeps its phrase, and the rest are found', () => {
    const heard = sung(12, [
      [2, 'hello'],
      [8, 'again'],
    ])
    const [first, second, third] = alignLines(heard, [
      line(2, 'Hello'),
      line(5, '29 seconds'),
      line(8, 'Again'),
    ])
    expect(first?.words).toHaveLength(1)
    expect(second).toBeNull()
    expect(third?.words[0]?.startSeconds).toBeCloseTo(7.965, 2)
  })

  test('a song with no words has none', () => {
    expect(alignLines(sung(2, []), [line(0, '…')])).toEqual([null])
    expect(alignLines(new Float32Array(), [line(0, 'Hi')])).toEqual([null])
  })
})

describe('the word times', () => {
  const LINES = [line(1, 'Hello there'), line(4, 'You')]
  const TIMED: TimedWords = [
    { score: -0.5, words: [{ startSeconds: 1.1, text: 'Hello ' }] },
    { score: SURE - 1, words: [{ startSeconds: 4.2, text: 'You' }] },
  ]
  const make = (listen: ListenToSong, now = () => 0) =>
    makeWordTimes(
      makeWordTimesCache(new Database(':memory:', { strict: true })),
      listen,
      now,
    )

  test('only a sure line gets its words', () => {
    const [sure, unsure] = withWords(LINES, TIMED)
    expect(sure?.words).toHaveLength(1)
    expect(unsure?.words).toEqual([])
  })

  test('a song that is mostly guesswork keeps its phrases', () => {
    const unsure = { score: SURE - 1, words: [] }
    expect(withWords(LINES, [TIMED[0] ?? null, unsure, unsure])).toBe(LINES)
  })

  test('a song is listened to once, and its other lyrics anew', async () => {
    let listened = 0
    await Effect.gen(function* () {
      const times = yield* make(() => {
        listened += 1
        return Effect.succeed(TIMED)
      })
      expect(yield* times.known('song', LINES)).toEqual(Option.none())
      yield* times.listen('song', LINES)
      yield* times.listen('song', LINES)
      expect(listened).toBe(1)
      expect(yield* times.known('song', LINES)).toEqual(
        Option.some(withWords(LINES, TIMED)),
      )
      const others = [line(1, 'Hello you')]
      expect(yield* times.known('song', others)).toEqual(Option.none())
    }).pipe(Effect.scoped, Effect.runPromise)
  })

  test('a song that failed keeps its phrases for a while', async () => {
    let now = 0
    await Effect.gen(function* () {
      const times = yield* make(
        videoId =>
          Effect.fail(
            new WordTimesError({ videoId, reason: 'NotNow', message: 'full' }),
          ),
        () => now,
      )
      yield* times.listen('song', LINES)
      expect(yield* times.known('song', LINES)).toEqual(Option.some(LINES))
      now = 16 * 60 * 1000
      expect(yield* times.known('song', LINES)).toEqual(Option.none())
    }).pipe(Effect.scoped, Effect.runPromise)
  })

  test('lyrics with word times, or in another script, are left alone', async () => {
    await Effect.gen(function* () {
      const times = yield* make(() => Effect.die('not asked for'))
      const written = [
        { ...line(1, 'Hi'), words: [{ startSeconds: 1, text: 'Hi' }] },
      ]
      for (const lines of [written, [line(1, '안녕')], []]) {
        expect(yield* times.known('song', lines)).toEqual(Option.some(lines))
      }
    }).pipe(Effect.scoped, Effect.runPromise)
  })

  test('one song at a time, and one given up makes room for the next', async () => {
    const started: Array<string> = []
    await Effect.gen(function* () {
      const times = yield* make(videoId => {
        started.push(videoId)
        return videoId === 'first' ? Effect.never : Effect.succeed(TIMED)
      })
      const first = yield* Effect.forkChild(times.listen('first', LINES))
      yield* Effect.yieldNow
      const second = yield* Effect.forkChild(times.listen('second', LINES))
      yield* Effect.yieldNow
      expect(started).toEqual(['first'])
      yield* Fiber.interrupt(first)
      yield* Fiber.join(second)
      expect(started).toEqual(['first', 'second'])
    }).pipe(Effect.scoped, Effect.runPromise)
  })
})
