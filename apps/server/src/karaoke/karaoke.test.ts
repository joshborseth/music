import { describe, expect, test } from 'bun:test'
import { Effect, Option } from 'effect'
import { FileSystem, Path } from 'effect'
import {
  mkdir,
  mkdtemp,
  readdir,
  rm,
  utimes,
  writeFile,
} from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { BunServices } from '@effect/platform-bun'

import {
  KARAOKE_VERSION,
  isCurrentTrack,
  makeKaraokeCache,
  trackText,
  tracksToEvict,
} from './cache.ts'
import { CHUNK, STRIDE, chunkStarts, separateVocals } from './separate.ts'
import {
  KaraokeError,
  PLAN_SONGS,
  type SongFacts,
  planOf,
  progressOf,
  spareBytes,
  statusOf,
} from './service.ts'
import { BINS, N_FFT, framesOf, makeStft, reflectPad } from './stft.ts'

/** A test signal: a few tones and some noise, deterministic. */
const signal = (length: number, seed: number): Float32Array => {
  const out = new Float32Array(length)
  let state = seed
  for (let i = 0; i < length; i++) {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648
    out[i] =
      0.3 * Math.sin(i * 0.01 * seed) +
      0.2 * Math.sin(i * 0.173) +
      0.05 * (state / 2_147_483_648 - 0.5)
  }
  return out
}

/**
 * The largest difference between `a` and `b`, leaving out `edge` samples at
 * each end: Demucs's STFT drops the frames that reach past a chunk's ends,
 * so its first and last 1536 samples never come back whole (in Demucs too;
 * a song's chunks overlap, and their edges weigh almost nothing).
 */
const maxDifference = (a: Float32Array, b: Float32Array, edge = 0): number => {
  let most = 0
  for (let i = edge; i < a.length - edge; i++) {
    most = Math.max(most, Math.abs((a[i] ?? 0) - (b[i] ?? 0)))
  }
  return most
}

describe('stft', () => {
  test('reflectPad mirrors without repeating the edge sample', () => {
    const padded = reflectPad(Float32Array.from([1, 2, 3, 4]), 2, 3)
    expect([...padded]).toEqual([3, 2, 1, 2, 3, 4, 3, 2, 1])
  })

  test('a chunk has one frame per hop, rounded up', () => {
    expect(framesOf(CHUNK)).toBe(336)
    expect(framesOf(1024)).toBe(1)
    expect(framesOf(1025)).toBe(2)
  })

  test('the inverse gives back the audio the forward read', () => {
    const stft = makeStft()
    const length = 20_000
    const left = signal(length, 3)
    const right = signal(length, 7)
    const spectrogram = stft.forward([left, right])
    expect(spectrogram.length).toBe(4 * BINS * framesOf(length))
    const [backLeft, backRight] = stft.inverse(spectrogram, 2, length)
    expect(backLeft).toBeDefined()
    expect(backRight).toBeDefined()
    // Inside, only the dropped Nyquist bin is lost, which these barely use.
    expect(
      maxDifference(left, backLeft ?? new Float32Array(), 1536),
    ).toBeLessThan(1e-3)
    expect(
      maxDifference(right, backRight ?? new Float32Array(), 1536),
    ).toBeLessThan(1e-3)
  })

  test('a tone lands in its own bin, scaled as torch.stft normalizes', () => {
    const stft = makeStft()
    const bin = 64
    const length = N_FFT * 4
    const tone = new Float32Array(length)
    for (let i = 0; i < length; i++)
      tone[i] = Math.cos((2 * Math.PI * bin * i) / N_FFT)
    const spectrogram = stft.forward([tone])
    const frames = framesOf(length)
    const middle = Math.floor(frames / 2)
    const real = spectrogram[bin * frames + middle] ?? 0
    const imag = spectrogram[BINS * frames + bin * frames + middle] ?? 0
    // Σ w[n]·cos² = N/4 under a Hann window, over √N.
    expect(Math.hypot(real, imag)).toBeCloseTo(N_FFT / 4 / Math.sqrt(N_FFT), 2)
  })
})

describe('separateVocals', () => {
  test('chunks overlap by a quarter and cover the whole song', () => {
    expect(chunkStarts(1)).toEqual([0])
    expect(chunkStarts(CHUNK + 1)).toEqual([0, STRIDE])
    const starts = chunkStarts(10 * CHUNK)
    expect((starts.at(-1) ?? 0) + CHUNK).toBeGreaterThanOrEqual(10 * CHUNK)
  })

  test('a model that answers the whole mix as vocals gives back the song', async () => {
    const length = CHUNK + STRIDE + 12_345
    const song = { left: signal(length, 5), right: signal(length, 11) }
    const progress: Array<[number, number]> = []
    // Its spectral branch is the input spectrogram, its time branch silent.
    const vocals = await separateVocals(
      song,
      makeStft(),
      async (wave, spectrogram) => {
        expect(wave.length).toBe(2 * CHUNK)
        return { spectrogram, wave: new Float32Array(wave.length) }
      },
      (done, total) => progress.push([done, total]),
    )
    // Where chunks overlap, a chunk's lost edge weighs under 1%.
    expect(maxDifference(vocals.left, song.left, 1536)).toBeLessThan(1e-2)
    expect(maxDifference(vocals.right, song.right, 1536)).toBeLessThan(1e-2)
    expect(progress).toEqual([
      [1, 3],
      [2, 3],
      [3, 3],
    ])
  })

  test('the time branch adds in, and a chunk past the end is padded with silence', async () => {
    const length = 5000
    const song = { left: signal(length, 2), right: signal(length, 9) }
    const vocals = await separateVocals(song, makeStft(), async wave => ({
      spectrogram: new Float32Array(4 * BINS * framesOf(CHUNK)),
      wave: wave.map(sample => sample * 0.5),
    }))
    for (let i = 0; i < length; i += 499) {
      expect(vocals.left[i]).toBeCloseTo((song.left[i] ?? 0) * 0.5, 5)
      expect(vocals.right[i]).toBeCloseTo((song.right[i] ?? 0) * 0.5, 5)
    }
  })
})

describe('the service', () => {
  const facts = (overrides: Partial<SongFacts>): SongFacts => ({
    videoId: 'abcdefghijk',
    isReady: false,
    maybeWorking: Option.none(),
    maybeFailure: Option.none(),
    maybeNoModel: Option.none(),
    ...overrides,
  })

  test('statusOf: ready wins, then no model, then working, then failed', () => {
    expect(statusOf(facts({ isReady: true })).state).toBe('Ready')
    expect(
      statusOf(facts({ isReady: true, maybeNoModel: Option.some('gone') }))
        .state,
    ).toBe('Ready')
    expect(statusOf(facts({ maybeNoModel: Option.some('gone') }))).toEqual({
      videoId: 'abcdefghijk',
      state: 'Unavailable',
      progress: 0,
      message: 'gone',
    })
    expect(
      statusOf(
        facts({
          maybeWorking: Option.some({ videoId: 'abcdefghijk', progress: 0.25 }),
        }),
      ),
    ).toEqual({
      videoId: 'abcdefghijk',
      state: 'Separating',
      progress: 0.25,
      message: null,
    })
    expect(
      statusOf(
        facts({
          maybeWorking: Option.some({ videoId: 'someoneelse', progress: 0.5 }),
        }),
      ).state,
    ).toBe('Queued')
    const error = new KaraokeError({
      videoId: 'abcdefghijk',
      reason: 'Failed',
      message: 'broke',
    })
    expect(statusOf(facts({ maybeFailure: Option.some(error) }))).toEqual({
      videoId: 'abcdefghijk',
      state: 'Failed',
      progress: 0,
      message: 'broke',
    })
  })

  test('planOf keeps valid ids, each once, up to the limit', () => {
    expect(
      planOf(['abcdefghijk', 'no spaces!', 'abcdefghijk', 'zyxwvutsrqp']),
    ).toEqual(['abcdefghijk', 'zyxwvutsrqp'])
    const many = Array.from({ length: 10 }, (_, i) => `song${i}xxxxxx`)
    expect(planOf(many)).toHaveLength(PLAN_SONGS)
  })

  test("progressOf reads the runner's lines", () => {
    expect(progressOf('progress 3 12')).toEqual(Option.some(0.25))
    expect(progressOf('progress 0 0')).toEqual(Option.none())
    expect(progressOf('some warning')).toEqual(Option.none())
  })

  test('spareBytes counts available memory and half the free swap', () => {
    const meminfo = [
      'MemTotal:       16000000 kB',
      'MemAvailable:    2000000 kB',
      'SwapFree:        4000000 kB',
    ].join('\n')
    expect(spareBytes(meminfo)).toEqual(Option.some(4_000_000 * 1024))
    expect(spareBytes('nothing here')).toEqual(Option.none())
  })
})

describe('the cache', () => {
  test('only a track of this version counts', () => {
    expect(isCurrentTrack(trackText('abcdefghijk', 1))).toBe(true)
    expect(
      isCurrentTrack(
        JSON.stringify({
          version: KARAOKE_VERSION + 1,
          videoId: 'x',
          madeAt: 1,
        }),
      ),
    ).toBe(false)
    expect(isCurrentTrack('not json')).toBe(false)
  })

  test('tracksToEvict drops the least recently used until under 90% of the cap', () => {
    const tracks = [
      { name: 'a', size: 40, usedAt: 3 },
      { name: 'b', size: 40, usedAt: 1 },
      { name: 'c', size: 40, usedAt: 2 },
    ]
    expect(tracksToEvict(tracks, 200)).toEqual([])
    expect(tracksToEvict(tracks, 100).map(track => track.name)).toEqual(['b'])
    expect(tracksToEvict(tracks, 80).map(track => track.name)).toEqual([
      'b',
      'c',
    ])
  })

  test('keeps a made track, evicts the oldest, and clears leftovers', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'karaoke-'))
    try {
      const program = Effect.gen(function* () {
        const fs = yield* FileSystem.FileSystem
        const path = yield* Path.Path
        const cache = makeKaraokeCache(fs, path, directory, 250)
        for (const [videoId, usedAt] of [
          ['oldoldoldol', 1000],
          ['newnewnewne', 3000],
        ] as const) {
          yield* Effect.promise(async () => {
            await mkdir(cache.partFolder(videoId))
            await writeFile(
              join(cache.partFolder(videoId), 'instrumental.m4a'),
              new Uint8Array(100),
            )
            await writeFile(
              join(cache.partFolder(videoId), 'vocals.m4a'),
              new Uint8Array(50),
            )
          })
          expect(yield* cache.isReady(videoId)).toBe(false)
          yield* cache.keep(videoId, usedAt)
          expect(yield* cache.isReady(videoId)).toBe(true)
          yield* Effect.promise(() =>
            utimes(
              join(cache.folder(videoId), 'track.json'),
              usedAt / 1000,
              usedAt / 1000,
            ),
          )
        }
        yield* Effect.promise(() => mkdir(cache.partFolder('strayxxxxxx')))
        yield* cache.evict(true)
        return yield* Effect.promise(() => readdir(directory))
      })
      const left = await Effect.runPromise(
        program.pipe(Effect.provide(BunServices.layer)),
      )
      expect(left).toEqual(['newnewnewne'])
    } finally {
      await rm(directory, { recursive: true, force: true })
    }
  })
})
