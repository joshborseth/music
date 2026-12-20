import { afterAll, describe, expect, test } from 'bun:test'
import { Effect, Layer, ManagedRuntime, Option, Schema } from 'effect'
import { HttpRouter } from 'effect/http'
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  truncateSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { BunHttpServer, BunServices } from '@effect/platform-bun'
import { Tv } from '@music/shared'

import type { VisualPlan } from './plans.ts'
import {
  type FilmSettings,
  encoderArgs,
  pipelineScript,
  progressOf,
  rendererArgs,
  shellQuote,
} from './render.ts'
import { FilmRoutes } from './routes.ts'
import { bareScript, filmScripts } from './script.ts'
import {
  type CachedFilm,
  FilmQueue,
  type PrepareFilm,
  SongFilm,
  engineKey,
  filmFileOf,
  filmsToEvict,
  makeSongFilm,
  offsetsFrom,
  rendererVersion,
} from './service.ts'
import { AnnexBIndexer, keyframeProblem } from './stream.ts'

const FAKE_RENDERER = fileURLToPath(
  new URL('./fakeRenderer.ts', import.meta.url),
)
const root = mkdtempSync(join(tmpdir(), 'music-film-test-'))
afterAll(() => rmSync(root, { recursive: true, force: true }))

const settings: FilmSettings = {
  width: 1920,
  height: 1080,
  fps: 60,
  keyframeEvery: 60,
  quality: 'film',
  renderGpu: 1,
  urgentGpu: 0,
  encoder: 'nvenc',
  encodeGpu: 0,
  cq: 20,
  maxMbps: 25,
}

// THE STREAM INDEX

/** A NAL with its start code: `type`, then a few payload bytes. */
const nal = (type: number, size = 6, long = true) => [
  ...(long ? [0, 0, 0, 1] : [0, 0, 1]),
  type,
  ...Array.from({ length: size }, (_, i) => 0x40 + ((i * 7) % 60)),
]
/** A frame: a delimiter, and a keyframe's parameter sets and IDR or a slice. */
const frame = (isKey: boolean, size = 10) =>
  isKey
    ? [...nal(9, 1), ...nal(7, 8), ...nal(8, 3, false), ...nal(5, size)]
    : [...nal(9, 1), ...nal(1, size, false)]

describe('the stream index', () => {
  const frames = [
    frame(true, 30),
    frame(false, 5),
    frame(false, 17),
    frame(true, 12),
    frame(false, 3),
  ]
  const stream = new Uint8Array(frames.flat())
  const starts = frames.reduce<Array<number>>(
    (at, bytes, index) => [...at, (at[index] ?? 0) + bytes.length],
    [0],
  )

  const indexIn = (chunks: ReadonlyArray<Uint8Array>) => {
    const indexer = new AnnexBIndexer()
    for (const chunk of chunks) indexer.push(chunk)
    return indexer
  }

  test('finds each frame however the stream is chunked', () => {
    const sizes = [1, 2, 3, 4, 5, 7, 13, stream.length]
    for (const size of sizes) {
      const chunks: Array<Uint8Array> = []
      for (let at = 0; at < stream.length; at += size) {
        chunks.push(stream.slice(at, at + size))
      }
      const indexer = indexIn(chunks)
      // The last frame is complete only at the end.
      expect(indexer.frames.map(f => f.offset)).toEqual(starts.slice(0, 4))
      expect(indexer.readyBytes).toBe(starts[4] ?? -1)
      indexer.finish()
      expect(indexer.frames.map(f => f.offset)).toEqual(starts.slice(0, 5))
      expect(indexer.frames.map(f => f.isKey)).toEqual([
        true,
        false,
        false,
        true,
        false,
      ])
      expect(indexer.readyBytes).toBe(stream.length)
      expect(indexer.strayNals).toBe(0)
    }
  })

  test('a frame is ready only once the next one starts', () => {
    const indexer = new AnnexBIndexer()
    const first = frames[0] ?? []
    indexer.push(new Uint8Array(first))
    expect(indexer.frames).toEqual([])
    expect(indexer.readyBytes).toBe(0)
    // Half the next delimiter's start code: still not.
    indexer.push(new Uint8Array([0, 0]))
    expect(indexer.frames).toEqual([])
    indexer.push(new Uint8Array([0, 1, 9]))
    expect(indexer.frames).toEqual([{ offset: 0, isKey: true }])
    expect(indexer.readyBytes).toBe(first.length)
  })

  test('an IDR without its parameter sets is no keyframe', () => {
    const indexer = indexIn([
      new Uint8Array([...nal(9, 1), ...nal(5, 4), ...frame(false)]),
    ])
    indexer.finish()
    expect(indexer.frames.map(f => f.isKey)).toEqual([false, false])
  })

  test('checks a keyframe every second', () => {
    const key = (isKey: boolean, offset: number) => ({ offset, isKey })
    const good = Array.from({ length: 130 }, (_, i) => key(i % 60 === 0, i))
    expect(keyframeProblem(good, 60)).toBeNull()
    const bad = good.map((f, i) => (i === 120 ? key(false, i) : f))
    expect(keyframeProblem(bad, 60)).toContain('frame 120')
  })
})

// THE RENDERER AND THE ENCODER

describe('the render pipeline', () => {
  test("reads music-film's progress", () => {
    expect(
      progressOf('film: 1920x1080 60 fps 14400 frames gpu=1 NVIDIA P104-100'),
    ).toEqual(Option.some({ _tag: 'Started', frames: 14400 }))
    expect(progressOf('film: frame 600/14400 612.5 fps')).toEqual(
      Option.some({ _tag: 'Frame', done: 600, frames: 14400, fps: 612.5 }),
    )
    expect(progressOf('film: error: no GPU')).toEqual(Option.none())
  })

  test('encodes as the TV decodes', () => {
    const args = encoderArgs(settings).join(' ')
    expect(args).toContain(
      '-f rawvideo -pix_fmt nv12 -color_range tv -colorspace bt709 -s 1920x1080 -r 60 -i pipe:0',
    )
    expect(args).toContain('-vf format=yuv420p')
    expect(args).toContain(
      '-color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709',
    )
    expect(args).toContain('-c:v h264_nvenc -gpu 0')
    expect(args).toContain('-cq 20')
    expect(args).toContain('-maxrate 25M -bufsize 50M')
    expect(args).toContain('-no-scenecut 1')
    expect(args).toContain('-aud 1')
    expect(args).toContain('-profile:v high -level 4.2 -g 60 -bf 0')
    expect(args).toContain(
      'h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0',
    )
    expect(args).toEndWith('-f h264 pipe:1')
    const x264 = encoderArgs({ ...settings, encoder: 'x264', cq: 22 }).join(' ')
    expect(x264).toContain('-c:v libx264 -preset veryfast -crf 22')
    expect(x264).toContain('-sc_threshold 0')
    expect(x264).toContain('repeat-headers=1:aud=1')
  })

  test('passes music-film only the inputs it has', () => {
    const files = {
      pcm: '/w/song.pcm',
      analysis: '/w/analysis.json',
      script: '/w/script.json',
      cover: Option.some('/w/cover.jpg'),
      depth: Option.none(),
      montage: Option.some({ atlas: '/m/a.jpg', meta: '/w/montage.json' }),
    }
    expect(rendererArgs(files, settings)).toEqual([
      '--pcm',
      '/w/song.pcm',
      '--analysis',
      '/w/analysis.json',
      '--script',
      '/w/script.json',
      '--cover',
      '/w/cover.jpg',
      '--montage',
      '/m/a.jpg',
      '--montage-meta',
      '/w/montage.json',
      '--width',
      '1920',
      '--height',
      '1080',
      '--fps',
      '60',
      '--gpu',
      '1',
      '--quality',
      'film',
      '--format',
      'nv12',
    ])
  })

  test('quotes every word for the shell, and says which program failed', async () => {
    expect(shellQuote("it's")).toBe(`'it'\\''s'`)
    const dir = join(root, 'pipeline')
    mkdirSync(dir, { recursive: true })
    const script = pipelineScript(
      { renderer: '/bin/echo', ffmpeg: 'cat' },
      ["a b'c", '$HOME', '`x`'],
      [],
    )
    const ok = Bun.spawnSync(['bash', '-c', script])
    expect(ok.exitCode).toBe(0)
    expect(ok.stdout.toString()).toBe("a b'c $HOME `x`\n")
    const failing = pipelineScript({ renderer: 'false', ffmpeg: 'cat' }, [], [])
    const failed = Bun.spawnSync(['bash', '-c', failing])
    expect(failed.exitCode).toBe(1)
    expect(failed.stderr.toString()).toContain(
      'music-film exited 1, ffmpeg exited 0',
    )
  })
})

// THE SCRIPT

describe('what a film is told', () => {
  test('carries the lyrics its font can draw, keyed by them', () => {
    const lines = [line(1, 'Café — Москва'), line(4, '')]
    const { withLyrics, bare } = filmScripts(lines)
    expect(withLyrics.hasLyrics).toBe(true)
    expect(withLyrics.key).toMatch(/^[0-9a-f]{8}$/)
    expect(JSON.parse(withLyrics.json)).toEqual({ lines })
    expect(bare).toEqual(bareScript)
    expect(filmScripts([line(2, 'Café — Москва')]).withLyrics.key).not.toBe(
      withLyrics.key,
    )
  })

  test('draws no words it would leave half out', () => {
    // The TV's own subtitles show these instead.
    for (const lines of [
      [line(1, 'Oh yeah'), line(2, '사랑해')],
      [line(1, '恋をした')],
      [line(1, '♪')],
      [],
    ]) {
      expect(filmScripts(lines).withLyrics).toEqual(bareScript)
    }
  })
})

// THE CACHE

describe('the film cache', () => {
  test('keys films by the renderer and the settings that change them', () => {
    const key = engineKey('version abc', settings)
    expect(key).toMatch(/^[0-9a-f]{12}$/)
    expect(engineKey('version abc', settings)).toBe(key)
    expect(engineKey('version abd', settings)).not.toBe(key)
    expect(engineKey('version abc', { ...settings, cq: 21 })).not.toBe(key)
    expect(engineKey('version abc', { ...settings, width: 1280 })).not.toBe(key)
    // Where it runs doesn't change the film.
    expect(
      engineKey('version abc', {
        ...settings,
        encoder: 'x264',
        renderGpu: 0,
        encodeGpu: 1,
      }),
    ).toBe(key)
  })

  test('names its files', () => {
    expect(filmFileOf('dQw4w9WgXcQ.0123456789ab.01234567.json')).toEqual({
      kind: 'Film',
      videoId: 'dQw4w9WgXcQ',
      engine: '0123456789ab',
      script: '01234567',
      part: 'json',
    })
    // One from before films had scripts, so it can be cleared.
    expect(filmFileOf('dQw4w9WgXcQ.0123456789ab.h264')).toEqual({
      kind: 'Film',
      videoId: 'dQw4w9WgXcQ',
      engine: '0123456789ab',
      script: '',
      part: 'h264',
    })
    expect(filmFileOf('dQw4w9WgXcQ.0123456789ab.json.part')).toEqual({
      kind: 'Partial',
    })
    expect(filmFileOf('work')).toBeNull()
    expect(filmFileOf('notes.txt')).toBeNull()
  })

  test("drops other engines' films first, then the least lately shown", () => {
    const film = (
      videoId: string,
      engine: string,
      size: number,
      usedAt: number,
    ): CachedFilm => ({ videoId, engine, script: '01234567', size, usedAt })
    const cached = [
      film('new', 'aaaaaaaaaaaa', 40, 30),
      film('old', 'aaaaaaaaaaaa', 40, 10),
      film('mid', 'aaaaaaaaaaaa', 40, 20),
      film('stale', 'bbbbbbbbbbbb', 5, 99),
    ]
    expect(
      filmsToEvict(cached, 'aaaaaaaaaaaa', 1000).map(f => f.videoId),
    ).toEqual(['stale'])
    expect(
      filmsToEvict(cached, 'aaaaaaaaaaaa', 100).map(f => f.videoId),
    ).toEqual(['stale', 'old'])
  })

  test('serves the index from any frame', () => {
    const starts = [0, 10, 25, 31]
    expect(offsetsFrom(starts, 4, 40, 0)).toEqual([0, 10, 25, 31, 40])
    expect(offsetsFrom(starts, 4, 40, 2)).toEqual([25, 31, 40])
    expect(offsetsFrom(starts, 4, 40, 4)).toEqual([40])
    expect(offsetsFrom(starts, 4, 40, 5)).toEqual([])
    // Frames not ready yet aren't listed.
    expect(offsetsFrom(starts, 2, 25, 0)).toEqual([0, 10, 25])
    expect(offsetsFrom([], 0, 0, 0)).toEqual([])
  })
})

describe('the render queue', () => {
  const always = () => true
  const nextId = (queue: FilmQueue, needs: (id: string) => boolean = always) =>
    Option.map(queue.next(needs), next => [next.song.videoId, next.rank])

  test('renders what the TV asked for first, the latest first', () => {
    const queue = new FilmQueue()
    queue.plan('Queue:home', [
      { videoId: 'playing', artworkUrl: 'https://cover/1' },
      { videoId: 'next' },
    ])
    expect(nextId(queue)).toEqual(Option.some(['playing', 0]))
    queue.ask('asked1')
    queue.ask('asked2')
    expect(nextId(queue)).toEqual(Option.some(['asked2', 0]))
    queue.started('asked2')
    expect(nextId(queue)).toEqual(Option.some(['asked1', 0]))
    queue.started('asked1')
    expect(nextId(queue)).toEqual(Option.some(['playing', 0]))
    expect(
      Option.map(queue.next(always), next => next.song.artworkUrl),
    ).toEqual(Option.some('https://cover/1'))
  })

  test("goes through every queue's songs by their place", () => {
    const queue = new FilmQueue()
    queue.plan('Queue:a', [{ videoId: 'a0' }, { videoId: 'a1' }])
    queue.plan('Queue:b', [
      { videoId: 'b0' },
      { videoId: 'b1' },
      { videoId: 'b2' },
    ])
    const done = new Set<string>()
    const order: Array<unknown> = []
    for (;;) {
      const next = nextId(queue, id => !done.has(id))
      if (Option.isNone(next)) break
      order.push(next.value)
      done.add(String(next.value[0]))
    }
    expect(order).toEqual([
      ['a0', 0],
      ['b0', 0],
      ['a1', 1],
      ['b1', 1],
      ['b2', 2],
    ])
    expect(queue.rankOf('b2')).toBe(2)
    queue.plan('Queue:b', [])
    expect(queue.rankOf('b2')).toBeUndefined()
  })

  test('keeps only the latest few asks', () => {
    const queue = new FilmQueue()
    for (const id of ['1', '2', '3', '4', '5', '6']) queue.ask(id)
    expect(queue.rankOf('6')).toBe(0)
    expect(queue.rankOf('1')).toBeUndefined()
  })
})

// THE SERVICE AND ITS ROUTES, WITH A FAKE RENDERER

const SONG = 'songAAAAAAA'
const OTHER = 'songBBBBBBB'
const THIRD = 'songCCCCCCC'
/** The one song here with lyrics. */
const SUNG = 'songSUNGSUN'
const line = (startSeconds: number, text: string) => ({
  startSeconds,
  text,
  words: [],
})
const BARE = bareScript.key
const SUNG_LINES = [line(0.5, 'Sing it'), line(1.5, 'loud')]
const small = {
  ...settings,
  width: 160,
  height: 90,
  fps: 10,
  keyframeEvery: 10,
  encoder: 'x264' as const,
}

/** A test's own folder, an ffmpeg that notes its pid, and its inputs. */
const setUp = (name: string, seconds: number) => {
  const dir = join(root, name)
  mkdirSync(dir, { recursive: true })
  const pids = join(dir, 'ffmpeg.pid')
  const ffmpeg = join(dir, 'ffmpeg.sh')
  writeFileSync(ffmpeg, `#!/bin/sh\necho $$ > '${pids}'\nexec ffmpeg "$@"\n`)
  chmodSync(ffmpeg, 0o755)
  const prepare: PrepareFilm = (_song, script, workDir) =>
    Effect.sync(() => {
      writeFileSync(join(workDir, 'script.json'), script.json)
      writeFileSync(join(workDir, 'song.pcm'), new Uint8Array(400))
      writeFileSync(
        join(workDir, 'analysis.json'),
        JSON.stringify({ durationSeconds: seconds }),
      )
      return {
        pcm: join(workDir, 'song.pcm'),
        analysis: join(workDir, 'analysis.json'),
        script: join(workDir, 'script.json'),
        cover: Option.none(),
        depth: Option.none(),
        montage: Option.none(),
      }
    })
  const directory = join(dir, 'films')
  mkdirSync(directory, { recursive: true })
  const workDirectory = join(dir, 'work')
  let visualPlan: VisualPlan = {}
  /** Songs whose words can be timed, and how long it takes. */
  const untimed = new Map<string, Promise<void>>()
  const listened: Array<string> = []
  const runtime = ManagedRuntime.make(
    Layer.effect(SongFilm)(
      makeSongFilm({
        directory,
        workDirectory,
        maxBytes: 1024 * 1024 * 1024,
        tools: { renderer: FAKE_RENDERER, ffmpeg },
        settings: small,
        engine: 'abcdefabcdef',
        direct: videoId =>
          Effect.sync(() =>
            filmScripts(
              videoId === SUNG || untimed.has(videoId) ? SUNG_LINES : [],
              // Timed, the song's script changes.
              listened.includes(videoId)
                ? { ...visualPlan, keyWords: ['timed'] }
                : visualPlan,
              untimed.has(videoId) && !listened.includes(videoId),
            ),
          ),
        listen: videoId =>
          Effect.promise(async () => {
            await untimed.get(videoId)
            listened.push(videoId)
          }),
        prepare,
      }),
    ).pipe(Layer.provide(BunServices.layer)),
  )
  const songFilm = runtime.runPromise(
    Effect.gen(function* () {
      return yield* SongFilm
    }),
  )
  const routes = HttpRouter.toWebHandler(
    FilmRoutes.pipe(
      Layer.provide(Layer.effect(SongFilm)(Effect.promise(() => songFilm))),
      Layer.provide(BunHttpServer.layerHttpServices),
    ),
    { disableLogger: process.env['FILM_TEST_LOG'] === undefined },
  )
  const { handler } = routes
  const plan = async (source: string, videoIds: ReadonlyArray<string>) =>
    Effect.runPromise(
      (await songFilm).plan(
        source,
        videoIds.map(videoId => ({ videoId })),
      ),
    )
  const replan = async (videoId: string | null, next: VisualPlan) => {
    visualPlan = next
    await Effect.runPromise((await songFilm).replan(videoId))
  }
  const dispose = async () => {
    await routes.dispose()
    await runtime.dispose()
  }
  const get = (path: string, headers: Record<string, string> = {}) =>
    handler(new Request(`http://tv${path}`, { headers }))
  const film = async (videoId: string, from = 0, lyrics = false) => {
    const response = await get(
      `/tv/film?videoId=${videoId}&from=${from}${lyrics ? '&lyrics=true' : ''}`,
    )
    expect(response.status).toBe(200)
    return Schema.decodeUnknownSync(Tv.TvFilm)(await response.json())
  }
  /** Waits for the films made so far to be on the disk. */
  const saved = () =>
    waitFor(() =>
      Promise.resolve(
        readdirSync(workDirectory).length === 0 ? true : undefined,
      ),
    )
  return {
    dir,
    directory,
    workDirectory,
    saved,
    pids,
    get,
    film,
    plan,
    replan,
    untimed,
    listened,
    dispose,
  }
}

const waitFor = async <A>(
  check: () => Promise<A | undefined>,
  ms = 30_000,
): Promise<A> => {
  const until = Date.now() + ms
  while (Date.now() < until) {
    const value = await check()
    if (value !== undefined) return value
    await Bun.sleep(50)
  }
  throw new Error('timed out waiting')
}

const isAlive = (pid: number) => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

const pidIn = (file: string) => Number(readFileSync(file, 'utf8').trim())

describe('films with a fake renderer', () => {
  test('a film asked for is queued, rendered, and served whole', async () => {
    delete process.env['FAKE_FILM_FRAME_MS']
    const { film, get, directory, saved, dispose } = setUp('whole', 3)
    try {
      const first = await film(SONG)
      expect(first.status === 'Queued' || first.status === 'Rendering').toBe(
        true,
      )
      const ready = await waitFor(async () => {
        const answer = await film(SONG)
        return answer.status === 'Ready' ? answer : undefined
      })
      expect(ready.frames).toBe(30)
      expect(ready.readyFrames).toBe(30)
      expect(ready.offsets).toHaveLength(31)
      expect(ready.offsets[0]).toBe(0)
      expect(ready.fps).toBe(10)
      expect(ready.keyframeEvery).toBe(10)
      expect(ready.engine).toBe('abcdefabcdef')
      expect(ready.streamPath).toBe(
        `/tv/film.h264?videoId=${SONG}&engine=abcdefabcdef&script=${BARE}&render=${ready.render}`,
      )

      const whole = await get(ready.streamPath)
      expect(whole.status).toBe(200)
      expect(whole.headers.get('content-type')).toBe('video/h264')
      const bytes = new Uint8Array(await whole.arrayBuffer())
      expect(bytes.length).toBe(ready.offsets.at(-1) ?? -1)
      // Every frame starts with its delimiter; each second, a keyframe.
      const indexer = new AnnexBIndexer()
      indexer.push(bytes)
      indexer.finish()
      expect(indexer.frames.map(f => f.offset)).toEqual(
        ready.offsets.slice(0, -1),
      )
      expect(keyframeProblem(indexer.frames, 10)).toBeNull()
      expect(indexer.frames.filter(f => f.isKey)).toHaveLength(3)

      // Frames 10 to 19, by byte range, as the TV reads them.
      const start = ready.offsets[10] ?? 0
      const end = (ready.offsets[20] ?? 0) - 1
      const range = await get(ready.streamPath, {
        range: `bytes=${start}-${end}`,
      })
      expect(range.status).toBe(206)
      expect(range.headers.get('content-range')).toBe(
        `bytes ${start}-${end}/${bytes.length}`,
      )
      expect(new Uint8Array(await range.arrayBuffer())).toEqual(
        bytes.slice(start, end + 1),
      )
      expect(
        (await get(ready.streamPath, { range: `bytes=${bytes.length}-` }))
          .status,
      ).toBe(416)
      expect((await film(SONG, 25)).offsets).toEqual(ready.offsets.slice(25))
      // Another render's stream, or another engine's, is not this one.
      expect(
        (
          await get(
            ready.streamPath.replace(`render=${ready.render}`, 'render=x'),
          )
        ).status,
      ).toBe(404)
      expect(
        (await get(ready.streamPath.replace('abcdefabcdef', '000000000000')))
          .status,
      ).toBe(404)
      // Nothing left behind but the film, once it is saved.
      await saved()
      expect(readdirSync(directory).sort()).toEqual([
        `${SONG}.abcdefabcdef.${BARE}.h264`,
        `${SONG}.abcdefabcdef.${BARE}.json`,
      ])
    } finally {
      await dispose()
    }
  }, 60_000)

  test('a song has a film with its lyrics, and one without', async () => {
    const { film, get, directory, dispose } = setUp('lyrics', 1)
    const ready = (videoId: string, lyrics: boolean) =>
      waitFor(async () => {
        const answer = await film(videoId, 0, lyrics)
        return answer.status === 'Ready' ? answer : undefined
      })
    try {
      const sung = await ready(SUNG, true)
      expect(sung.lyrics).toBe(true)
      const bare = await ready(SUNG, false)
      expect(bare.lyrics).toBe(false)
      expect(bare.streamPath).not.toBe(sung.streamPath)
      // Both stay: turning lyrics off and on again renders nothing.
      expect((await film(SUNG, 0, true)).status).toBe('Ready')
      expect((await get(sung.streamPath)).status).toBe(200)
      expect((await get(bare.streamPath)).status).toBe(200)
      // A song without lyrics has one film, however it is asked for.
      const other = await ready(OTHER, true)
      expect(other.lyrics).toBe(false)
      expect((await film(OTHER, 0, false)).streamPath).toBe(other.streamPath)
      expect((await film(OTHER, 0, false)).status).toBe('Ready')
    } finally {
      await dispose()
    }
    // The songs up next are made the way the TV last asked.
    rmSync(directory, { recursive: true })
    const again = setUp('lyrics', 1)
    try {
      await again.film(OTHER, 0, false)
      await again.plan('Queue:home', [SUNG])
      await waitFor(async () =>
        existsSync(join(directory, `${SUNG}.abcdefabcdef.${BARE}.json`))
          ? true
          : undefined,
      )
      await again.film(OTHER, 0, true)
      await again.plan('Queue:home', [SUNG])
      const sungKey = filmScripts(SUNG_LINES).withLyrics.key
      await waitFor(async () =>
        existsSync(join(directory, `${SUNG}.abcdefabcdef.${sungKey}.json`))
          ? true
          : undefined,
      )
    } finally {
      await again.dispose()
    }
  }, 60_000)

  test('a new plan makes a new film, but not under the TV', async () => {
    process.env['FAKE_FILM_FRAME_MS'] = '20'
    const { film, plan, replan, dispose } = setUp('planned', 4)
    const ready = (videoId: string) =>
      waitFor(async () => {
        const answer = await film(videoId)
        return answer.status === 'Ready' ? answer : undefined
      })
    try {
      await plan('Queue:home', [SONG, OTHER])
      const playing = await waitFor(async () => {
        const answer = await film(SONG)
        return answer.readyFrames >= 5 ? answer : undefined
      })
      // Told of a new plan mid-song, the render under way goes on, and the
      // TV reads on in the same film.
      await replan(null, { intensity: 0.4 })
      const still = await waitFor(async () => {
        const answer = await film(SONG, playing.readyFrames)
        return answer.status === 'Ready' ? answer : undefined
      })
      expect(still.render).toBe(playing.render)
      // The song up next is made by the new plan, not the old.
      const next = await ready(OTHER)
      const planned = filmScripts([], { intensity: 0.4 }).bare.key
      expect(next.streamPath).toContain(`script=${planned}`)
      // Played again, the first song has the new plan too.
      const anew = await ready(SONG)
      expect(anew.streamPath).toContain(`script=${planned}`)
      // A film made by a plan before is there when it comes back.
      await plan('Queue:home', [])
      await replan(SONG, {})
      expect((await film(SONG)).render).toBe(playing.render)
    } finally {
      delete process.env['FAKE_FILM_FRAME_MS']
      await dispose()
    }
  }, 60_000)

  test('a song further off waits for its words, and the next one does not', async () => {
    const { film, plan, untimed, listened, directory, dispose } = setUp(
      'words',
      1,
    )
    const draft = filmScripts(SUNG_LINES).withLyrics.key
    const timed = filmScripts(SUNG_LINES, { keyWords: ['timed'] }).withLyrics
    const isMade = (videoId: string, script: string) =>
      existsSync(join(directory, `${videoId}.abcdefabcdef.${script}.json`))
    const made = (videoId: string, script: string) =>
      waitFor(async () => (isMade(videoId, script) ? true : undefined))
    let finish = () => {}
    const slow = new Promise<void>(resolve => {
      finish = resolve
    })
    for (const song of [SONG, OTHER, THIRD]) untimed.set(song, slow)
    try {
      await plan('Queue:home', [SONG, OTHER, THIRD])
      // The song playing and the next have films at once, by the phrase.
      await made(SONG, draft)
      await made(OTHER, draft)
      finish()
      await made(OTHER, timed.key)
      await made(THIRD, timed.key)
      // The song up next was listened to first, the one playing last.
      await waitFor(async () => (listened.length === 3 ? true : undefined))
      expect(listened).toEqual([OTHER, THIRD, SONG])
      expect(isMade(THIRD, draft)).toBe(false)
      // The one playing goes on in the film it has.
      const playing = await film(SONG, 1, true)
      expect(playing.streamPath).toContain(`script=${draft}`)
      expect(playing.status).toBe('Ready')
    } finally {
      await dispose()
    }
  }, 60_000)

  test('a film is served while it renders, frame by frame', async () => {
    process.env['FAKE_FILM_FRAME_MS'] = '40'
    const { film, get, dispose } = setUp('progressive', 8)
    try {
      await film(SONG)
      const partial = await waitFor(async () => {
        const answer = await film(SONG)
        return answer.status === 'Rendering' && answer.readyFrames >= 15
          ? answer
          : undefined
      })
      expect(partial.frames).toBe(80)
      expect(partial.renderFps).not.toBeNull()
      expect(partial.offsets).toHaveLength(partial.readyFrames + 1)
      const readyBytes = partial.offsets.at(-1) ?? 0
      const head = await get(partial.streamPath, {
        range: `bytes=0-${readyBytes - 1}`,
      })
      expect(head.status).toBe(206)
      expect(head.headers.get('content-range')).toBe(
        `bytes 0-${readyBytes - 1}/*`,
      )
      expect(head.headers.get('cache-control')).toBe('no-store')
      const bytes = new Uint8Array(await head.arrayBuffer())
      expect(bytes.length).toBe(readyBytes)
      for (const offset of partial.offsets.slice(0, -1)) {
        expect([...bytes.slice(offset, offset + 5)]).toEqual([0, 0, 0, 1, 9])
      }
      // Past the frames ready: not yet.
      const later = await get(partial.streamPath, {
        range: `bytes=${readyBytes}-${readyBytes + 100}`,
      })
      expect(later.status).toBe(416)
      // Asking from the last frame seen gets only what came since.
      const since = await film(SONG, partial.readyFrames)
      expect(since.offsetsFrom).toBe(partial.readyFrames)
      expect(since.offsets[0]).toBe(readyBytes)
      const ready = await waitFor(async () => {
        const answer = await film(SONG)
        return answer.status === 'Ready' ? answer : undefined
      })
      expect(ready.render).toBe(partial.render)
      // The frames served early are the film's frames.
      expect(ready.offsets.slice(0, partial.offsets.length)).toEqual([
        ...partial.offsets,
      ])
    } finally {
      delete process.env['FAKE_FILM_FRAME_MS']
      await dispose()
    }
  }, 60_000)

  test('a song skipped mid-render makes way for the one playing', async () => {
    process.env['FAKE_FILM_FRAME_MS'] = '200'
    const { film, plan, dispose } = setUp('skipped', 60)
    const isRendering = (videoId: string) =>
      waitFor(async () =>
        (await film(videoId, 1)).status === 'Rendering' ? true : undefined,
      )
    try {
      await plan('Queue:home', [SONG, OTHER])
      await isRendering(SONG)
      await plan('Queue:home', [THIRD, OTHER])
      await isRendering(THIRD)
    } finally {
      delete process.env['FAKE_FILM_FRAME_MS']
      await dispose()
    }
  }, 30_000)

  test('a song the TV asks for stops a render of one up next, and kills it whole', async () => {
    const { dir, directory, pids, film, plan, dispose } = setUp('preempt', 1)
    const rendererPid = join(dir, 'renderer.pid')
    try {
      // SONG has its film, so the queue's next song (rank 1) renders.
      await film(SONG)
      await waitFor(async () =>
        (await film(SONG)).status === 'Ready' ? true : undefined,
      )
      process.env['FAKE_FILM_FRAME_MS'] = '30'
      process.env['FAKE_FILM_PID_FILE'] = rendererPid
      rmSync(pids, { force: true })
      await plan('Queue:home', [SONG, OTHER])
      await waitFor(async () =>
        existsSync(rendererPid) && existsSync(pids) ? true : undefined,
      )
      expect((await film(OTHER)).status).toBe('Rendering')
      const renderer = pidIn(rendererPid)
      const ffmpeg = pidIn(pids)
      expect(isAlive(renderer)).toBe(true)
      expect(isAlive(ffmpeg)).toBe(true)
      // The TV asks for THIRD: OTHER's render stops, both its programs end,
      // its partial stream goes, and THIRD renders.
      rmSync(rendererPid)
      expect((await film(THIRD)).status).toBe('Queued')
      await waitFor(async () =>
        !isAlive(renderer) && !isAlive(ffmpeg) ? true : undefined,
      )
      await waitFor(async () =>
        (await film(THIRD)).status === 'Rendering' ? true : undefined,
      )
      expect((await film(OTHER)).status).toBe('Queued')
      expect(
        existsSync(join(directory, `${OTHER}.abcdefabcdef.${BARE}.h264`)),
      ).toBe(false)
      // Closing the service mid-render leaves no process behind either.
      await waitFor(async () => (existsSync(rendererPid) ? true : undefined))
      const third = pidIn(rendererPid)
      const thirdFfmpeg = pidIn(pids)
      await dispose()
      await waitFor(async () =>
        !isAlive(third) && !isAlive(thirdFfmpeg) ? true : undefined,
      )
    } finally {
      delete process.env['FAKE_FILM_FRAME_MS']
      delete process.env['FAKE_FILM_PID_FILE']
      await dispose()
    }
  }, 60_000)

  test('a failed render is reported and not tried again', async () => {
    process.env['FAKE_FILM_FAIL_AT'] = '5'
    const { film, get, directory, dispose } = setUp('failing', 3)
    try {
      await film(SONG)
      const failed = await waitFor(async () => {
        const response = await get(`/tv/film?videoId=${SONG}`)
        return response.status === 404 ? await response.text() : undefined
      })
      expect(failed).toContain('failing at frame 5')
      expect(failed).toContain('music-film exited 1')
      await Bun.sleep(200)
      expect((await get(`/tv/film?videoId=${SONG}`)).status).toBe(404)
      expect(readdirSync(directory)).toEqual([])
    } finally {
      delete process.env['FAKE_FILM_FAIL_AT']
      await dispose()
    }
  }, 60_000)

  test('starts by clearing other engines and unfinished streams, and keeps its own', async () => {
    const {
      directory,
      workDirectory,
      saved,
      film,
      dispose: first,
    } = setUp('startup', 2)
    let ready: Tv.TvFilm
    try {
      ready = await waitFor(async () => {
        const answer = await film(SONG)
        return answer.status === 'Ready' ? answer : undefined
      })
      await saved()
    } finally {
      await first()
    }
    writeFileSync(join(directory, `${OTHER}.000000000000.json`), '{}')
    writeFileSync(join(directory, `${OTHER}.000000000000.h264`), 'x')
    writeFileSync(
      join(directory, `${OTHER}.abcdefabcdef.${BARE}.h264`),
      'cut off',
    )
    // This engine's, but from before films had scripts.
    writeFileSync(join(directory, `${OTHER}.111111111111.h264`), 'x')
    mkdirSync(join(workDirectory, 'left-over'), { recursive: true })
    const again = setUp('startup', 2)
    try {
      const kept = await again.film(SONG)
      expect(kept.status).toBe('Ready')
      expect(kept.render).toBe(ready.render)
      expect(readdirSync(directory).sort()).toEqual([
        `${SONG}.abcdefabcdef.${BARE}.h264`,
        `${SONG}.abcdefabcdef.${BARE}.json`,
      ])
      expect(readdirSync(workDirectory)).toEqual([])
    } finally {
      await again.dispose()
    }
  }, 60_000)

  test('drops a film that a power cut left short of its index', async () => {
    const { directory, saved, film, dispose: first } = setUp('cut-short', 2)
    try {
      await waitFor(async () =>
        (await film(SONG)).status === 'Ready' ? true : undefined,
      )
      await saved()
    } finally {
      await first()
    }
    const stream = join(directory, `${SONG}.abcdefabcdef.${BARE}.h264`)
    truncateSync(stream, 100)
    const again = setUp('cut-short', 2)
    try {
      expect((await again.film(SONG)).status).not.toBe('Ready')
    } finally {
      await again.dispose()
    }
  }, 60_000)

  test("reads the renderer's version, or knows it by its file", async () => {
    const run = (renderer: string) =>
      Effect.runPromise(
        rendererVersion(renderer).pipe(Effect.provide(BunServices.layer)),
      )
    process.env['FAKE_FILM_VERSION'] = 'abc1234'
    expect(await run(FAKE_RENDERER)).toBe('version abc1234')
    delete process.env['FAKE_FILM_VERSION']
    expect(await run(FAKE_RENDERER)).toMatch(/^binary [0-9a-f]{16}$/)
  })
})
