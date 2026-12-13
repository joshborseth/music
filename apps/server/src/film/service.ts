import {
  Array,
  Config,
  Context,
  Duration,
  Effect,
  Fiber,
  FileSystem,
  Layer,
  Option,
  Order,
  Path,
  Queue,
  Schema,
  Scope,
  Stream,
} from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'
import { createHash } from 'node:crypto'
import { fileURLToPath } from 'node:url'
import sharp from 'sharp'

import { Tv } from '@music/shared'

import { ANALYZER_VERSION } from '../analysis/analyze.ts'
import { SongAnalysis } from '../analysis/service.ts'
import { VIDEO_ID } from '../audio.ts'
import { AudioStore } from '../audioStore.ts'
import { makeFailureMemory } from '../background.ts'
import { CoverDepth, depthKey } from '../depth/service.ts'
import { SongMontage } from '../montage/service.ts'
import { largestArtworkUrl } from '../tvCatalog/mapping.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import {
  FilmError,
  type FilmInputFiles,
  type FilmSettings,
  type FilmTools,
  nvencWorks,
  renderFilm,
} from './render.ts'

/*
 * Each song's film for the TV: its visuals rendered ahead by `music-film`
 * on the GPU and encoded to H.264 (`render.ts`), so the TV plays a video
 * instead of drawing every scene itself. One render at a time (the GPU and
 * the encoder are shared): the songs the TV asked for, the latest first,
 * then the songs playing now in each person's queue, then the ones up next
 * (`plan`, from the prefetcher, only while a TV watches). A film is served
 * while it renders, frame by frame as they are encoded, so the TV can start
 * on it at once. Finished films are kept on disk under a size cap, the
 * least lately shown dropped first, by the engine that made them (the
 * renderer's version and the encoding settings): a film from another
 * engine is never served, and is deleted first.
 */

/** Bump when the encoding changes in a way `FilmSettings` doesn't show. */
export const FILM_FORMAT = 1
/** A song whose render failed is not tried again for this long. */
const FAILURE_RETRY_MS = 60 * 60 * 1000
const FAILURES_KEPT = 500
/** Songs the TV asked for, kept waiting at most. */
const ASKED_AT_MOST = 4
/** Each queue's songs, from the one playing, that get a film made early. */
export const QUEUE_FILMS = 3
/** The longest a render may take. */
const RENDER_TIMEOUT = Duration.minutes(40)
const DEFAULT_MAX_BYTES = 30 * 1024 * 1024 * 1024
const EVICT_TO_FRACTION = 0.9
const VERSION_TIMEOUT = Duration.seconds(10)
const COVER_SIZE = 544
const COVER_TIMEOUT = Duration.seconds(15)
/** How long a render waits for a cover's depth or a montage it doesn't have. */
const EXTRAS_WAIT = Duration.seconds(1)

/** A song to render, and its cover when the asker knows it. */
export interface FilmSong {
  readonly videoId: string
  readonly artworkUrl?: string | undefined
}

/**
 * The cache key of the films an engine makes: the renderer's version, the
 * analyzer's (a film is drawn from the song's analysis, so a new analysis
 * times its moments anew), and every setting that changes the stream,
 * hashed short enough for a name.
 */
export const engineKey = (
  rendererVersion: string,
  settings: FilmSettings,
): string =>
  createHash('sha256')
    .update(
      JSON.stringify({
        format: FILM_FORMAT,
        rendererVersion,
        analyzerVersion: ANALYZER_VERSION,
        width: settings.width,
        height: settings.height,
        fps: settings.fps,
        keyframeEvery: settings.keyframeEvery,
        quality: settings.quality,
        cq: settings.cq,
        maxMbps: settings.maxMbps,
      }),
    )
    .digest('hex')
    .slice(0, 12)

/** What a file in the film folder is. */
export type FilmFile =
  | {
      readonly kind: 'Film'
      readonly videoId: string
      readonly engine: string
      readonly part: 'json' | 'h264'
    }
  | { readonly kind: 'Partial' }

export const filmFileOf = (name: string): FilmFile | null => {
  if (name.endsWith('.part')) return { kind: 'Partial' }
  const match = /^([\w-]+)\.([0-9a-f]{12})\.(json|h264)$/u.exec(name)
  if (match === null) return null
  return {
    kind: 'Film',
    videoId: match[1] ?? '',
    engine: match[2] ?? '',
    part: match[3] === 'json' ? 'json' : 'h264',
  }
}

/** A finished film kept beside its stream. */
const Stored = Schema.Struct({
  engine: Schema.String,
  render: Schema.String,
  fps: Schema.Number,
  width: Schema.Number,
  height: Schema.Number,
  keyframeEvery: Schema.Number,
  /** Each frame's start, then the stream's length. */
  offsets: Schema.Array(Schema.Number),
})
type Stored = typeof Stored.Type
const StoredJson = Schema.fromJsonString(Schema.toCodecJson(Stored))
const decodeStored = Schema.decodeUnknownOption(StoredJson)
const encodeStored = Schema.encodeSync(StoredJson)

export const streamPathFor = (
  videoId: string,
  engine: string,
  render: string,
): string =>
  `/tv/film.h264?videoId=${encodeURIComponent(videoId)}&engine=${engine}&render=${render}`

/**
 * The part of an index from frame `from`: frames `from` up to
 * `readyFrames - 1`, then where the last ends (`TvFilm.offsets`).
 */
export const offsetsFrom = (
  starts: ReadonlyArray<number>,
  readyFrames: number,
  readyBytes: number,
  from: number,
): ReadonlyArray<number> =>
  from > readyFrames || readyFrames === 0
    ? []
    : [...starts.slice(from, readyFrames), readyBytes]

/** A film on disk: its two files' size, and when it was last shown. */
export interface CachedFilm {
  readonly videoId: string
  readonly engine: string
  readonly size: number
  readonly usedAt: number
}

/**
 * The films to delete to get under the cap: every one from another engine,
 * then the least lately shown, down to a share of the cap.
 */
export const filmsToEvict = (
  cached: ReadonlyArray<CachedFilm>,
  engine: string,
  maxBytes: number,
): ReadonlyArray<CachedFilm> => {
  const [current, stale] = [
    cached.filter(film => film.engine === engine),
    cached.filter(film => film.engine !== engine),
  ]
  let total = current.reduce((sum, film) => sum + film.size, 0)
  const evicted: Array<CachedFilm> = [...stale]
  if (total <= maxBytes) return evicted
  for (const film of Array.sort(
    current,
    Order.mapInput(Order.Number, (f: CachedFilm) => f.usedAt),
  )) {
    if (total <= maxBytes * EVICT_TO_FRACTION) break
    evicted.push(film)
    total -= film.size
  }
  return evicted
}

/**
 * The songs waiting for a film, in the order they are rendered: the ones
 * the TV asked for, the latest first; then each queue's songs by their
 * place in it (the one playing first), queue by queue.
 */
export class FilmQueue {
  private asked: Array<string> = []
  private readonly plans = new Map<string, ReadonlyArray<FilmSong>>()
  private readonly artwork = new Map<string, string>()

  /** The TV wants this song's film now. */
  ask(videoId: string): void {
    this.asked = [videoId, ...this.asked.filter(id => id !== videoId)].slice(
      0,
      ASKED_AT_MOST,
    )
  }

  /** A queue's songs, the one playing first: replaces its last plan. */
  plan(source: string, songs: ReadonlyArray<FilmSong>): void {
    if (songs.length === 0) this.plans.delete(source)
    else this.plans.set(source, songs)
    for (const song of songs) {
      if (song.artworkUrl !== undefined) {
        this.artwork.delete(song.videoId)
        this.artwork.set(song.videoId, song.artworkUrl)
        // Bounded: the oldest covers go first.
        while (this.artwork.size > 256) {
          const oldest = this.artwork.keys().next()
          if (oldest.done === true) break
          this.artwork.delete(oldest.value)
        }
      }
    }
  }

  /** How urgent the song is: 0 asked for or playing; none if not waiting. */
  rankOf(videoId: string): number | undefined {
    if (this.asked.includes(videoId)) return 0
    let best: number | undefined
    for (const songs of this.plans.values()) {
      const index = songs.findIndex(song => song.videoId === videoId)
      if (index !== -1 && (best === undefined || index < best)) best = index
    }
    return best
  }

  /** The next song to render, of those that `needs` one. */
  next(
    needs: (videoId: string) => boolean,
  ): Option.Option<{ readonly song: FilmSong; readonly rank: number }> {
    const song = (videoId: string): FilmSong => ({
      videoId,
      artworkUrl: this.artwork.get(videoId),
    })
    const asked = this.asked.find(needs)
    if (asked !== undefined) return Option.some({ song: song(asked), rank: 0 })
    const longest = Math.max(
      0,
      ...[...this.plans.values()].map(songs => songs.length),
    )
    for (let rank = 0; rank < longest; rank++) {
      for (const songs of this.plans.values()) {
        const planned = songs[rank]
        if (planned !== undefined && needs(planned.videoId)) {
          return Option.some({ song: song(planned.videoId), rank })
        }
      }
    }
    return Option.none()
  }

  /** The song's render started: it no longer waits as asked for. */
  started(videoId: string): void {
    this.asked = this.asked.filter(id => id !== videoId)
  }
}

/** What the TV gets asking for a song's film. */
export type FilmAnswer =
  | { readonly _tag: 'Film'; readonly film: Tv.TvFilm }
  /** Films are off here: no renderer. */
  | { readonly _tag: 'Off' }
  /** The song's render failed lately; it isn't tried again for a while. */
  | { readonly _tag: 'Failed'; readonly message: string }

/** A film's stream on disk, and how much of it may be read. */
export interface FilmStream {
  readonly path: string
  /** The bytes of whole frames: all of them once the film is finished. */
  readonly size: number
  readonly isComplete: boolean
}

export class SongFilm extends Context.Service<
  SongFilm,
  {
    /**
     * The song's film, from frame `from` on: finished, rendering, or, if
     * it has none, queued now ahead of everything else.
     */
    readonly film: (videoId: string, from: number) => Effect.Effect<FilmAnswer>
    /**
     * The song's stream, if it has a finished or rendering film, made by
     * `engine` in `render` when given.
     */
    readonly stream: (
      videoId: string,
      engine: Option.Option<string>,
      render: Option.Option<string>,
    ) => Effect.Effect<Option.Option<FilmStream>>
    /** One queue's songs, the one playing first: rendered in that order. */
    readonly plan: (
      source: string,
      songs: ReadonlyArray<FilmSong>,
    ) => Effect.Effect<void>
  }
>()('music/SongFilm') {}

/** The service when there is no renderer: no films, and nothing queued. */
export const filmsOff = SongFilm.of({
  film: () => Effect.succeed({ _tag: 'Off' }),
  stream: () => Effect.succeed(Option.none()),
  plan: () => Effect.void,
})

/** Lays out a song's input files in `workDir` for `music-film`. */
export type PrepareFilm = (
  song: FilmSong,
  workDir: string,
) => Effect.Effect<FilmInputFiles, FilmError>

/** The render under way. */
interface Rendering {
  readonly videoId: string
  rank: number
  readonly render: string
  /** Set as soon as the render is forked. */
  fiber: Fiber.Fiber<void> | undefined
  frames: number | null
  readonly starts: Array<number>
  readyBytes: number
  renderFps: number | null
}

/**
 * The service on a folder, a renderer, and a way to lay out a song's
 * inputs. Starts the one render fiber in the current scope.
 */
export const makeSongFilm = Effect.fnUntraced(function* (options: {
  readonly directory: string
  readonly maxBytes: number
  readonly tools: FilmTools
  readonly settings: FilmSettings
  readonly engine: string
  readonly prepare: PrepareFilm
}) {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
  const scope = yield* Scope.Scope
  const { directory, engine, settings } = options
  const workRoot = path.join(directory, 'work')

  const jsonPath = (videoId: string) =>
    path.join(directory, `${videoId}.${engine}.json`)
  const streamPath = (videoId: string) =>
    path.join(directory, `${videoId}.${engine}.h264`)

  /** The finished films of this engine, by song: their render's id. */
  const ready = new Map<string, string>()
  const queue = new FilmQueue()
  const failures = makeFailureMemory<FilmError>({
    retryMs: () => FAILURE_RETRY_MS,
    now: () => Date.now(),
    capacity: FAILURES_KEPT,
  })
  const wake = yield* Queue.sliding<void>(1)
  let current: Rendering | undefined

  // DISK

  const listFilms = Effect.gen(function* () {
    const names = yield* fs.readDirectory(directory)
    const films = new Map<string, CachedFilm & { complete: boolean }>()
    const strays: Array<string> = []
    for (const name of names) {
      const file = filmFileOf(name)
      if (file === null) continue
      const info = yield* Effect.option(fs.stat(path.join(directory, name)))
      if (Option.isNone(info)) continue
      if (file.kind === 'Partial') {
        strays.push(name)
        continue
      }
      const key = `${file.videoId}.${file.engine}`
      const before = films.get(key)
      films.set(key, {
        videoId: file.videoId,
        engine: file.engine,
        size: (before?.size ?? 0) + Number(info.value.size),
        usedAt: Math.max(
          before?.usedAt ?? 0,
          file.part === 'json'
            ? Option.match(info.value.mtime, {
                onNone: () => 0,
                onSome: date => date.getTime(),
              })
            : 0,
        ),
        complete: (before?.complete ?? false) || file.part === 'json',
      })
    }
    return { films: [...films.values()], strays }
  })

  const removeFilm = (videoId: string, filmEngine: string) =>
    Effect.forEach(
      ['json', 'h264'],
      part =>
        Effect.ignore(
          fs.remove(path.join(directory, `${videoId}.${filmEngine}.${part}`), {
            force: true,
          }),
        ),
      { discard: true },
    )

  const evict = Effect.gen(function* () {
    const { films } = yield* listFilms
    // A stream without its JSON is being rendered, or was cut off; it is
    // cleared as the server starts, not here.
    const doomed = filmsToEvict(
      films.filter(film => film.complete),
      engine,
      options.maxBytes,
    )
    for (const film of doomed) {
      yield* removeFilm(film.videoId, film.engine)
      if (film.engine === engine) ready.delete(film.videoId)
      yield* Effect.logInfo(
        film.engine === engine
          ? 'Film: dropped to keep under the cap'
          : 'Film: dropped, made by another engine',
        film.videoId,
      )
    }
  }).pipe(Effect.ignore)

  // As the server starts: films of other engines, streams a render left
  // unfinished, and work folders, all go; this engine's films are noted.
  yield* fs.makeDirectory(workRoot, { recursive: true }).pipe(Effect.orDie)
  yield* Effect.gen(function* () {
    yield* fs.remove(workRoot, { recursive: true })
    yield* fs.makeDirectory(workRoot, { recursive: true })
    const { films, strays } = yield* listFilms
    for (const name of strays) {
      yield* Effect.ignore(fs.remove(path.join(directory, name)))
    }
    for (const film of films) {
      if (!film.complete) {
        yield* removeFilm(film.videoId, film.engine)
        continue
      }
      if (film.engine !== engine) continue
      const stored = decodeStored(
        yield* fs.readFileString(jsonPath(film.videoId)),
      )
      if (Option.isSome(stored)) ready.set(film.videoId, stored.value.render)
      else yield* removeFilm(film.videoId, film.engine)
    }
  }).pipe(Effect.ignore)
  yield* evict

  const readStored = (videoId: string) =>
    fs.readFileString(jsonPath(videoId)).pipe(
      Effect.map(decodeStored),
      Effect.orElseSucceed(() => Option.none<Stored>()),
    )

  // RENDERING

  const needs = (videoId: string) =>
    !ready.has(videoId) &&
    current?.videoId !== videoId &&
    Option.isNone(failures.recent(videoId))

  const renderOne = (song: FilmSong, state: Rendering) =>
    Effect.gen(function* () {
      const { videoId } = song
      const workDir = path.join(workRoot, `${videoId}-${state.render}`)
      const started = Date.now()
      yield* fs.makeDirectory(workDir, { recursive: true })
      yield* Effect.logInfo('Film: rendering', videoId, `rank ${state.rank}`)
      const files = yield* options.prepare(song, workDir)
      const rendered = yield* renderFilm({
        videoId,
        tools: options.tools,
        settings,
        files,
        streamFile: streamPath(videoId),
        sink: {
          onStarted: frames => {
            state.frames = frames
          },
          onProgress: fps => {
            state.renderFps = fps
          },
          onFrames: (frames, readyBytes) => {
            for (let at = state.starts.length; at < frames.length; at++) {
              state.starts.push(frames[at]?.offset ?? 0)
            }
            state.readyBytes = readyBytes
          },
        },
      }).pipe(
        Effect.provideService(FileSystem.FileSystem, fs),
        Effect.provideService(ChildProcessSpawner.ChildProcessSpawner, spawner),
        Effect.timeoutOrElse({
          duration: RENDER_TIMEOUT,
          orElse: () =>
            Effect.fail(
              new FilmError({ videoId, message: 'the render timed out' }),
            ),
        }),
      )
      // The stream is in place already: the film is there once its JSON is.
      const json = jsonPath(videoId)
      yield* fs.writeFileString(
        `${json}.part`,
        encodeStored({
          engine,
          render: state.render,
          fps: settings.fps,
          width: settings.width,
          height: settings.height,
          keyframeEvery: settings.keyframeEvery,
          offsets: rendered.offsets,
        }),
      )
      yield* fs.rename(`${json}.part`, json)
      ready.set(videoId, state.render)
      const bytes = rendered.offsets.at(-1) ?? 0
      const seconds = (Date.now() - started) / 1000
      yield* Effect.logInfo(
        'Film rendered',
        videoId,
        `${rendered.frames} frames`,
        `${Math.round(bytes / 1024 / 1024)} MB`,
        `${seconds.toFixed(1)} s`,
        `${(rendered.frames / settings.fps / seconds).toFixed(1)}x real time`,
      )
    }).pipe(
      Effect.catchTag('PlatformError', error =>
        Effect.fail(
          new FilmError({ videoId: song.videoId, message: error.message }),
        ),
      ),
      Effect.onError(() => removeFilm(song.videoId, engine)),
      Effect.ensuring(
        Effect.ignore(
          fs.remove(path.join(workRoot, `${song.videoId}-${state.render}`), {
            recursive: true,
          }),
        ),
      ),
      Effect.tapError(error =>
        Effect.sync(() => failures.remember(song.videoId, error)).pipe(
          Effect.andThen(
            Effect.logWarning(
              'Film: render failed',
              song.videoId,
              error.message,
            ),
          ),
        ),
      ),
      // A bug is logged like a failure, and the next song goes on.
      Effect.catchDefect(defect =>
        Effect.sync(() =>
          failures.remember(
            song.videoId,
            new FilmError({ videoId: song.videoId, message: String(defect) }),
          ),
        ).pipe(
          Effect.andThen(
            Effect.logError('Film: render broke', song.videoId, String(defect)),
          ),
        ),
      ),
      Effect.ignore,
      Effect.andThen(evict),
    )

  /** Renders the next song, or waits to be woken. */
  const step = Effect.gen(function* () {
    const next = queue.next(needs)
    if (Option.isNone(next)) {
      yield* Queue.take(wake)
      return
    }
    const { song, rank } = next.value
    queue.started(song.videoId)
    const state: Rendering = {
      videoId: song.videoId,
      rank,
      render: Date.now().toString(36),
      fiber: undefined,
      frames: null,
      starts: [],
      readyBytes: 0,
      renderFps: null,
    }
    current = state
    const fiber = yield* Effect.forkIn(renderOne(song, state), scope)
    state.fiber = fiber
    yield* Fiber.await(fiber)
    current = undefined
  })
  yield* Effect.forkIn(Effect.forever(step), scope)

  /**
   * Wakes the render fiber, and stops a render of a song up next when a
   * more urgent one is waiting: its partial film goes, and it is rendered
   * again in its turn.
   */
  const reconsider = Effect.gen(function* () {
    if (current !== undefined) {
      current.rank = queue.rankOf(current.videoId) ?? current.rank
      const best = queue.next(needs)
      const fiber = current.fiber
      if (
        fiber !== undefined &&
        Option.isSome(best) &&
        best.value.rank < current.rank
      ) {
        yield* Effect.logInfo(
          'Film: stopping a render for a song more urgent',
          current.videoId,
          best.value.song.videoId,
        )
        yield* Effect.forkIn(Fiber.interrupt(fiber), scope)
      }
    }
    yield* Queue.offer(wake, undefined)
  })

  // SERVING

  const answer = (film: Tv.TvFilm): FilmAnswer => ({ _tag: 'Film', film })

  const film = (videoId: string, from: number): Effect.Effect<FilmAnswer> =>
    Effect.gen(function* () {
      const base = {
        videoId,
        engine,
        fps: settings.fps,
        width: settings.width,
        height: settings.height,
        keyframeEvery: settings.keyframeEvery,
      }
      if (ready.has(videoId)) {
        const stored = yield* readStored(videoId)
        if (Option.isSome(stored)) {
          yield* Effect.ignore(
            fs.utimes(jsonPath(videoId), new Date(), new Date()),
          )
          const { offsets, render } = stored.value
          const frames = offsets.length - 1
          return answer({
            ...base,
            status: 'Ready',
            render,
            frames,
            readyFrames: frames,
            renderFps: null,
            offsetsFrom: from,
            offsets: offsetsFrom(offsets, frames, offsets.at(-1) ?? 0, from),
            streamPath: streamPathFor(videoId, engine, render),
          })
        }
        ready.delete(videoId)
      }
      const rendering = current
      if (rendering?.videoId === videoId) {
        const readyFrames = rendering.starts.length
        return answer({
          ...base,
          status: 'Rendering',
          render: rendering.render,
          frames: rendering.frames,
          readyFrames,
          renderFps: rendering.renderFps,
          offsetsFrom: from,
          offsets: offsetsFrom(
            rendering.starts,
            readyFrames,
            rendering.readyBytes,
            from,
          ),
          streamPath: streamPathFor(videoId, engine, rendering.render),
        })
      }
      const failed = failures.recent(videoId)
      if (Option.isSome(failed)) {
        const answered: FilmAnswer = {
          _tag: 'Failed',
          message: failed.value.message,
        }
        return answered
      }
      queue.ask(videoId)
      yield* reconsider
      return answer({
        ...base,
        status: 'Queued',
        render: '',
        frames: null,
        readyFrames: 0,
        renderFps: null,
        offsetsFrom: from,
        offsets: [],
        streamPath: streamPathFor(videoId, engine, ''),
      })
    })

  const stream = (
    videoId: string,
    maybeEngine: Option.Option<string>,
    maybeRender: Option.Option<string>,
  ) =>
    Effect.gen(function* () {
      if (Option.isSome(maybeEngine) && maybeEngine.value !== engine) {
        return Option.none<FilmStream>()
      }
      const matches = (render: string) =>
        Option.isNone(maybeRender) || maybeRender.value === render
      const rendering = current
      if (rendering?.videoId === videoId && matches(rendering.render)) {
        return Option.some({
          path: streamPath(videoId),
          size: rendering.readyBytes,
          isComplete: false,
        })
      }
      const render = ready.get(videoId)
      if (render === undefined || !matches(render)) {
        return Option.none<FilmStream>()
      }
      const stored = yield* readStored(videoId)
      return Option.map(stored, saved => ({
        path: streamPath(videoId),
        size: saved.offsets.at(-1) ?? 0,
        isComplete: true,
      }))
    })

  const plan = (source: string, songs: ReadonlyArray<FilmSong>) =>
    Effect.suspend(() => {
      queue.plan(
        source,
        songs.filter(song => VIDEO_ID.test(song.videoId)),
      )
      return reconsider
    })

  return SongFilm.of({
    // Video IDs name files here, and come from any client.
    film: (videoId, from) =>
      VIDEO_ID.test(videoId)
        ? film(videoId, Math.max(0, Math.floor(from)))
        : Effect.succeed({ _tag: 'Failed', message: 'not a video ID' }),
    stream: (videoId, maybeEngine, maybeRender) =>
      VIDEO_ID.test(videoId)
        ? stream(videoId, maybeEngine, maybeRender)
        : Effect.succeed(Option.none()),
    plan,
  })
})

// THE LIVE SERVICE

/**
 * The renderer's version: the line `music-film --version` prints, or,
 * when it doesn't answer to that, a hash of the binary.
 */
export const rendererVersion = (
  renderer: string,
): Effect.Effect<
  string,
  never,
  FileSystem.FileSystem | ChildProcessSpawner.ChildProcessSpawner
> =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const asked = yield* Effect.gen(function* () {
      const handle = yield* spawner.spawn(
        ChildProcess.make(renderer, ['--version'], { stderr: 'ignore' }),
      )
      const [text, code] = yield* Effect.all(
        [Stream.mkString(Stream.decodeText(handle.stdout)), handle.exitCode],
        { concurrency: 'unbounded' },
      )
      const line = text.trim().split('\n')[0]?.trim() ?? ''
      return code === 0 && line !== '' ? Option.some(line) : Option.none()
    }).pipe(
      Effect.scoped,
      Effect.timeoutOption(VERSION_TIMEOUT),
      Effect.map(Option.flatten),
      Effect.orElseSucceed(() => Option.none<string>()),
    )
    if (Option.isSome(asked)) return `version ${asked.value}`
    // The binary's bytes, not its time: a deploy copies it, which changes
    // its time but not the films it draws.
    const bytes = yield* fs.readFile(renderer).pipe(Effect.option)
    return Option.match(bytes, {
      onNone: () => 'unknown',
      onSome: contents =>
        `binary ${createHash('sha256').update(contents).digest('hex').slice(0, 16)}`,
    })
  })

/** `music-film` in the release's `dist/`, beside the TV app. */
const DEFAULT_RENDERER = fileURLToPath(
  new URL('../../../../dist/music-film', import.meta.url),
)

export const SongFilmLive = Layer.effect(SongFilm)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const analysis = yield* SongAnalysis
    const audioStore = yield* AudioStore
    const coverDepth = yield* CoverDepth
    const songMontage = yield* SongMontage
    const youTubeMusic = yield* YouTubeMusic
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const directory = yield* Config.String('FILM_CACHE_DIR').pipe(
      Config.withDefault(path.join(home, '.cache', 'music', 'film')),
    )
    const maxBytes = yield* Config.Number('FILM_CACHE_MAX_BYTES').pipe(
      Config.withDefault(DEFAULT_MAX_BYTES),
    )
    const renderer = yield* Config.String('FILM_RENDERER_PATH').pipe(
      Config.withDefault(DEFAULT_RENDERER),
    )
    const ffmpeg = yield* Config.String('FFMPEG_PATH').pipe(
      Config.withDefault('ffmpeg'),
    )
    const fps = yield* Config.Int('FILM_FPS').pipe(Config.withDefault(60))
    const wantedEncoder = yield* Config.Literals(
      ['auto', 'nvenc', 'x264'],
      'FILM_ENCODER',
    ).pipe(Config.withDefault('auto'))
    const baseSettings: FilmSettings = {
      width: yield* Config.Int('FILM_WIDTH').pipe(Config.withDefault(1920)),
      height: yield* Config.Int('FILM_HEIGHT').pipe(Config.withDefault(1080)),
      fps,
      keyframeEvery: fps,
      quality: yield* Config.String('FILM_QUALITY').pipe(
        Config.withDefault('film'),
      ),
      renderGpu: yield* Config.Int('FILM_RENDER_GPU').pipe(
        Config.withDefault(1),
      ),
      encodeGpu: yield* Config.Int('FILM_ENCODE_GPU').pipe(
        Config.withDefault(0),
      ),
      encoder: 'nvenc',
      cq: yield* Config.Number('FILM_CQ').pipe(Config.withDefault(20)),
      maxMbps: yield* Config.Number('FILM_MAX_MBPS').pipe(
        Config.withDefault(25),
      ),
    }
    const withPlatform = <A, E>(
      effect: Effect.Effect<
        A,
        E,
        FileSystem.FileSystem | ChildProcessSpawner.ChildProcessSpawner
      >,
    ) =>
      effect.pipe(
        Effect.provideService(FileSystem.FileSystem, fs),
        Effect.provideService(ChildProcessSpawner.ChildProcessSpawner, spawner),
      )

    if (!(yield* fs.exists(renderer).pipe(Effect.orElseSucceed(() => false)))) {
      yield* Effect.logInfo(
        'Film: no renderer, so the TV keeps its live visuals',
        renderer,
      )
      return filmsOff
    }
    const encoder =
      wantedEncoder === 'x264'
        ? 'x264'
        : (yield* withPlatform(nvencWorks(ffmpeg, baseSettings)))
          ? 'nvenc'
          : 'x264'
    if (wantedEncoder === 'nvenc' && encoder === 'x264') {
      yield* Effect.logWarning(
        'Film: NVENC does not work here, so films encode with libx264',
        `GPU ${baseSettings.encodeGpu}`,
      )
    }
    const settings: FilmSettings = { ...baseSettings, encoder }
    const version = yield* withPlatform(rendererVersion(renderer))
    const engine = engineKey(version, settings)
    yield* Effect.logInfo(
      'Film: rendering films',
      renderer,
      version,
      `engine ${engine}`,
      `${settings.width}x${settings.height} ${settings.fps} fps`,
      encoder === 'nvenc' ? `NVENC on GPU ${settings.encodeGpu}` : 'libx264',
    )

    const fail = (videoId: string) => (message: string) =>
      new FilmError({ videoId, message })
    const encodeAnalysis = Schema.encodeUnknownEffect(
      Schema.toCodecJson(Tv.TvAnalysis),
    )
    const encodeMontage = Schema.encodeUnknownEffect(
      Schema.toCodecJson(Tv.TvMontage),
    )

    /** The cover, as the visuals crop it, as a JPEG. */
    const coverJpeg = (artworkUrl: string) =>
      Effect.tryPromise({
        try: async signal => {
          const url = Option.getOrElse(depthKey(artworkUrl), () => {
            throw new Error('not an artwork URL')
          })
          const response = await fetch(url, { signal })
          if (!response.ok) throw new Error(`HTTP ${response.status}`)
          const jpeg = await sharp(new Uint8Array(await response.arrayBuffer()))
            .resize(COVER_SIZE, COVER_SIZE, { fit: 'cover' })
            .jpeg({ quality: 92 })
            .toBuffer()
          return new Uint8Array(jpeg.buffer, jpeg.byteOffset, jpeg.length)
        },
        catch: error => String(error),
      }).pipe(
        Effect.timeoutOrElse({
          duration: COVER_TIMEOUT,
          orElse: () => Effect.fail('timed out'),
        }),
      )

    const artworkOf = (song: FilmSong) =>
      song.artworkUrl !== undefined
        ? Effect.succeed(Option.some(song.artworkUrl))
        : youTubeMusic.getSong(song.videoId).pipe(
            Effect.map(details =>
              Option.fromNullishOr(largestArtworkUrl(details.song.artwork)),
            ),
            Effect.orElseSucceed(() => Option.none<string>()),
          )

    /** Runs ffmpeg at a low priority; fails with its log's tail. */
    const decodePcm = (videoId: string, input: string, output: string) =>
      Effect.gen(function* () {
        const handle = yield* spawner.spawn(
          ChildProcess.make(
            'nice',
            [
              '-n',
              '15',
              ffmpeg,
              '-nostdin',
              '-hide_banner',
              '-loglevel',
              'error',
              '-y',
              '-i',
              input,
              '-vn',
              '-ac',
              '1',
              '-ar',
              '44100',
              '-f',
              'f32le',
              output,
            ],
            { forceKillAfter: Duration.seconds(2) },
          ),
        )
        const [log, code] = yield* Effect.all(
          [Stream.mkString(Stream.decodeText(handle.stderr)), handle.exitCode],
          { concurrency: 'unbounded' },
        )
        if (code !== 0) {
          return yield* fail(videoId)(
            `decoding the song: ffmpeg exited ${code}: ${log.trim().slice(-300)}`,
          )
        }
      }).pipe(
        Effect.scoped,
        Effect.catchTag('PlatformError', error =>
          Effect.fail(fail(videoId)(error.message)),
        ),
      )

    const prepare: PrepareFilm = (song, workDir) =>
      Effect.gen(function* () {
        const { videoId } = song
        const at = (name: string) => path.join(workDir, name)
        const songAnalysis = yield* analysis
          .analysis(videoId)
          .pipe(Effect.mapError(error => fail(videoId)(error.message)))
        const analysisJson = yield* encodeAnalysis(songAnalysis).pipe(
          Effect.mapError(error => fail(videoId)(String(error))),
        )
        yield* fs.writeFileString(
          at('analysis.json'),
          JSON.stringify(analysisJson),
        )
        yield* audioStore
          .ensure(videoId)
          .pipe(Effect.mapError(error => fail(videoId)(error.message)))
        const source = yield* audioStore
          .open(videoId)
          .pipe(Effect.mapError(error => fail(videoId)(error.message)))
        if (source._tag !== 'Stored') {
          return yield* fail(videoId)('the song is not on disk')
        }
        yield* decodePcm(videoId, source.path, at('song.pcm'))

        // The cover and its depth, and the montage, when they can be had
        // quickly: the film is drawn without them otherwise.
        const artworkUrl = yield* artworkOf(song)
        const cover = yield* Option.match(artworkUrl, {
          onNone: () => Effect.succeed(Option.none<string>()),
          onSome: url =>
            coverJpeg(url).pipe(
              Effect.flatMap(jpeg => fs.writeFile(at('cover.jpg'), jpeg)),
              Effect.as(Option.some(at('cover.jpg'))),
              Effect.catch(error =>
                Effect.logWarning(
                  'Film: no cover',
                  videoId,
                  String(error),
                ).pipe(Effect.as(Option.none<string>())),
              ),
            ),
        })
        const depth = yield* Option.match(artworkUrl, {
          onNone: () => Effect.succeed(Option.none<string>()),
          onSome: url =>
            coverDepth.depthPng(url).pipe(
              Effect.timeoutOption(EXTRAS_WAIT),
              Effect.flatMap(
                Option.match({
                  onNone: () => Effect.succeed(Option.none<string>()),
                  onSome: png =>
                    fs
                      .writeFile(at('depth.png'), png)
                      .pipe(Effect.as(Option.some(at('depth.png')))),
                }),
              ),
              Effect.orElseSucceed(() => Option.none<string>()),
            ),
        })
        const montage = yield* songMontage.montage(videoId).pipe(
          Effect.timeoutOption(EXTRAS_WAIT),
          Effect.flatMap(
            Option.match({
              onNone: () => Effect.succeed(Option.none()),
              onSome: made =>
                Effect.gen(function* () {
                  const atlas = yield* songMontage.atlasFile(videoId)
                  if (Option.isNone(atlas)) return Option.none()
                  const meta = yield* encodeMontage(made)
                  yield* fs.writeFileString(
                    at('montage.json'),
                    JSON.stringify(meta),
                  )
                  return Option.some({
                    atlas: atlas.value,
                    meta: at('montage.json'),
                  })
                }),
            }),
          ),
          Effect.orElseSucceed(() => Option.none()),
        )
        return {
          pcm: at('song.pcm'),
          analysis: at('analysis.json'),
          cover,
          depth,
          montage,
        } satisfies FilmInputFiles
      }).pipe(
        Effect.catchTag('PlatformError', error =>
          Effect.fail(fail(song.videoId)(error.message)),
        ),
      )

    yield* fs.makeDirectory(directory, { recursive: true }).pipe(Effect.orDie)
    return yield* makeSongFilm({
      directory,
      maxBytes,
      tools: { renderer, ffmpeg },
      settings,
      engine,
      prepare,
    }).pipe(
      Effect.provideService(FileSystem.FileSystem, fs),
      Effect.provideService(Path.Path, path),
      Effect.provideService(ChildProcessSpawner.ChildProcessSpawner, spawner),
    )
  }),
)
