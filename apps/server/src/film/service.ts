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

import { type LyricLine, Tv } from '@music/shared'

import { ANALYZER_VERSION } from '../analysis/analyze.ts'
import { SongAnalysis } from '../analysis/service.ts'
import { VIDEO_ID } from '../audio.ts'
import { AudioStore } from '../audioStore.ts'
import { makeFailureMemory } from '../background.ts'
import { CoverDepth, depthKey } from '../depth/service.ts'
import { TimedLyrics } from '../lyrics/service.ts'
import { SongMontage } from '../montage/service.ts'
import { largestArtworkUrl } from '../tvCatalog/mapping.ts'
import { WordTimes } from '../words/service.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import { VisualPlans } from './plans.ts'
import {
  FilmError,
  type FilmInputFiles,
  type FilmSettings,
  type FilmTools,
  nvencWorks,
  renderFilm,
} from './render.ts'
import { type FilmScript, type FilmScripts, filmScripts } from './script.ts'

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
 * renderer's version and the encoding settings) and by their script (the
 * lyrics drawn into them, `script.ts`): a film from another engine is never
 * served, and is deleted first. A song has a film with its lyrics and one
 * without, made only when the TV wants them: the songs up next are made the
 * way the TV last asked.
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
/** The least between two tries at a song whose words didn't come. */
const LISTEN_AGAIN_AFTER = Duration.minutes(1)
/** How long a render waits for a cover's depth or a montage it doesn't have. */
const EXTRAS_WAIT = Duration.seconds(1)
/** A song's lyrics are looked up again after this long, if it had none. */
const SCRIPTS_RETRY_MS = 30 * 60 * 1000
const SCRIPTS_KEPT = 300
/**
 * A song longer than this is encoded straight to the disk: its stream might
 * not fit in RAM.
 */
const LONGEST_IN_RAM_SECONDS = 8 * 60
/** `music-film` reads the song as mono 32-bit samples at 44.1 kHz. */
const PCM_BYTES_PER_SECOND = 44_100 * 4
/** Finished films whose frame index is kept in memory. */
const INDEXES_KEPT = 4
/**
 * A finished film goes to the disk in pieces of this size, each on the disk
 * before the next, with a rest between of several times as long as the
 * piece took, and at least this long. Half a gigabyte at once has kept this
 * machine's SSD from answering anyone else for seconds; like this, a disk
 * that struggles gets less to do, and the film waits in RAM.
 */
const SAVE_PIECE = 4 * 1024 * 1024
const SAVE_REST_MS = 60
const SAVE_RESTS = 4
/**
 * A song this far up next is rendered even before its words are timed: its
 * film is there in time whatever happens. One further off waits for them,
 * and is rendered once.
 */
const DRAFTS_TO_RANK = 1
/**
 * The rank of a song being rendered that was skipped: after the one playing,
 * before the ones up next, since it is under way.
 */
const SKIPPED_RANK = 0.5
/**
 * With this many finished films waiting in RAM, only a song the TV wants
 * now is rendered.
 */
const UNSAVED_AT_MOST = 2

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
      /** Its script's key; none on films from before scripts. */
      readonly script: string
      readonly part: 'json' | 'h264'
    }
  | { readonly kind: 'Partial' }

export const filmFileOf = (name: string): FilmFile | null => {
  if (name.endsWith('.part')) return { kind: 'Partial' }
  const match =
    /^([\w-]+)\.([0-9a-f]{12})(?:\.([0-9a-f]{8}))?\.(json|h264)$/u.exec(name)
  if (match === null) return null
  return {
    kind: 'Film',
    videoId: match[1] ?? '',
    engine: match[2] ?? '',
    script: match[3] ?? '',
    part: match[4] === 'json' ? 'json' : 'h264',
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
  script: string,
  render: string,
): string =>
  `/tv/film.h264?videoId=${encodeURIComponent(videoId)}&engine=${engine}&script=${script}&render=${render}`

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
  readonly script: string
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

  /** The songs up next, the nearest first, and then the ones playing. */
  upcoming(): ReadonlyArray<string> {
    const songs = [...this.plans.values()].flatMap(planned =>
      planned.map((song, index) => ({ videoId: song.videoId, index })),
    )
    const later = songs.filter(({ index }) => index > 0)
    return [
      ...Array.sort(
        later,
        Order.mapInput(Order.Number, (song: { index: number }) => song.index),
      ),
      ...songs.filter(({ index }) => index === 0),
    ].map(({ videoId }) => videoId)
  }

  /** The next song to render, of those that `needs` one. */
  next(
    needs: (videoId: string, rank: number) => boolean,
  ): Option.Option<{ readonly song: FilmSong; readonly rank: number }> {
    const song = (videoId: string): FilmSong => ({
      videoId,
      artworkUrl: this.artwork.get(videoId),
    })
    const asked = this.asked.find(videoId => needs(videoId, 0))
    if (asked !== undefined) return Option.some({ song: song(asked), rank: 0 })
    const longest = Math.max(
      0,
      ...[...this.plans.values()].map(songs => songs.length),
    )
    for (let rank = 0; rank < longest; rank++) {
      for (const songs of this.plans.values()) {
        const planned = songs[rank]
        if (planned !== undefined && needs(planned.videoId, rank)) {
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
     * The song's film, from frame `from` on, with its lyrics drawn into it
     * or without: finished, rendering, or, if it has none, queued now ahead
     * of everything else.
     */
    readonly film: (
      videoId: string,
      from: number,
      lyrics: boolean,
    ) => Effect.Effect<FilmAnswer>
    /** A film's stream, if that film is finished or rendering. */
    readonly stream: (film: {
      readonly videoId: string
      readonly engine: string
      readonly script: string
      readonly render: string
    }) => Effect.Effect<Option.Option<FilmStream>>
    /** One queue's songs, the one playing first: rendered in that order. */
    readonly plan: (
      source: string,
      songs: ReadonlyArray<FilmSong>,
    ) => Effect.Effect<void>
    /**
     * What a song's film is told has changed, or (null) every song's. A
     * song playing now keeps the film it has until it plays again.
     */
    readonly replan: (videoId: string | null) => Effect.Effect<void>
  }
>()('music/SongFilm') {}

/** The service when there is no renderer: no films, and nothing queued. */
export const filmsOff = SongFilm.of({
  film: () => Effect.succeed({ _tag: 'Off' }),
  stream: () => Effect.succeed(Option.none()),
  plan: () => Effect.void,
  replan: () => Effect.void,
})

/** Lays out a song's input files in `workDir` for `music-film`. */
export type PrepareFilm = (
  song: FilmSong,
  script: FilmScript,
  workDir: string,
) => Effect.Effect<FilmInputFiles, FilmError>

/** The render under way. */
interface Rendering {
  readonly videoId: string
  readonly script: FilmScript
  rank: number
  readonly render: string
  /** Where the stream is as it is encoded. */
  streamFile: string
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
  /**
   * Where a song's input files and its growing stream go while it renders:
   * RAM, so that a slow disk holds up neither the render nor the TV
   * reading it.
   */
  readonly workDirectory: string
  readonly maxBytes: number
  readonly tools: FilmTools
  readonly settings: FilmSettings
  readonly engine: string
  /** What a song's films are told. */
  readonly direct: (videoId: string) => Effect.Effect<FilmScripts>
  /** Times the song's words, after which `direct` has more to tell. */
  readonly listen: (videoId: string) => Effect.Effect<void>
  readonly prepare: PrepareFilm
}) {
  const fs = yield* FileSystem.FileSystem
  const path = yield* Path.Path
  const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
  const scope = yield* Scope.Scope
  const { directory, engine, settings } = options
  const workRoot = options.workDirectory

  /** A film's name on disk, before its ending. */
  const nameOf = (film: {
    readonly videoId: string
    readonly engine: string
    readonly script: string
  }) =>
    [film.videoId, film.engine, film.script]
      .filter(part => part !== '')
      .join('.')
  const jsonPath = (videoId: string, script: string) =>
    path.join(directory, `${nameOf({ videoId, engine, script })}.json`)
  const streamPath = (videoId: string, script: string) =>
    path.join(directory, `${nameOf({ videoId, engine, script })}.h264`)

  /** The finished films of this engine, by song and script: their render's id. */
  const ready = new Map<string, string>()
  const readyKey = (videoId: string, script: string) => `${videoId}.${script}`
  const queue = new FilmQueue()
  const failures = makeFailureMemory<FilmError>({
    retryMs: () => FAILURE_RETRY_MS,
    now: () => Date.now(),
    capacity: FAILURES_KEPT,
  })
  const wake = yield* Queue.sliding<void>(1)
  let current: Rendering | undefined

  // SCRIPTS

  const scripts = new Map<string, { at: number; scripts: FilmScripts }>()
  /** Whether the TV, as it last asked, has lyrics drawn into its films. */
  let wantsLyrics = true

  /**
   * The scripts of films being watched while a new plan waits for the song's
   * next play: a film changed under the TV would leave it with nothing to
   * show until the new one caught up with the song.
   */
  const watched = new Map<string, FilmScripts>()
  /**
   * The scripts songs had before their words were timed. A film made from
   * one still shows if its song plays before the better one is ready.
   */
  const drafts = new Map<string, FilmScripts>()
  /** Goes up as plans change, so a script worked out meanwhile is redone. */
  let planned = 0

  /** What the song's films are told, worked out once (or again: `anew`). */
  const scriptsOf = (videoId: string, anew = false) =>
    Effect.gen(function* () {
      const known = scripts.get(videoId)
      if (
        !anew &&
        known !== undefined &&
        (known.scripts.withLyrics.hasLyrics ||
          Date.now() - known.at < SCRIPTS_RETRY_MS)
      ) {
        return known.scripts
      }
      let made: FilmScripts
      let before: number
      do {
        before = planned
        made = yield* options.direct(videoId)
      } while (before !== planned)
      scripts.delete(videoId)
      scripts.set(videoId, { at: Date.now(), scripts: made })
      for (const oldest of scripts.keys()) {
        if (scripts.size <= SCRIPTS_KEPT) break
        scripts.delete(oldest)
      }
      return made
    })

  /** The script the song's film is made from now, once it is known. */
  const wantedScript = (videoId: string): FilmScript | undefined => {
    const known = watched.get(videoId) ?? scripts.get(videoId)?.scripts
    return wantsLyrics ? known?.withLyrics : known?.bare
  }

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
      const key = nameOf(file)
      const before = films.get(key)
      films.set(key, {
        videoId: file.videoId,
        engine: file.engine,
        script: file.script,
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

  const removeFilm = (film: {
    readonly videoId: string
    readonly engine: string
    readonly script: string
  }) =>
    Effect.forEach(
      ['json', 'h264'],
      part =>
        Effect.ignore(
          fs.remove(path.join(directory, `${nameOf(film)}.${part}`), {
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
      yield* removeFilm(film)
      if (film.engine === engine) {
        ready.delete(readyKey(film.videoId, film.script))
      }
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
        yield* removeFilm(film)
        continue
      }
      if (film.engine !== engine) continue
      const stored = decodeStored(
        yield* fs.readFileString(jsonPath(film.videoId, film.script)),
      )
      const stream = yield* fs.stat(streamPath(film.videoId, film.script))
      // Nothing waits for a film to reach the disk, so one finished just
      // before a power cut may be short.
      if (
        Option.isSome(stored) &&
        Number(stream.size) === stored.value.offsets.at(-1)
      ) {
        ready.set(readyKey(film.videoId, film.script), stored.value.render)
      } else yield* removeFilm(film)
    }
  }).pipe(Effect.ignore)
  yield* evict

  /** The indexes last read: the TV asks for a film's stream in many parts. */
  const indexes = new Map<string, Stored>()
  const rememberIndex = (key: string, stored: Stored) => {
    indexes.delete(key)
    indexes.set(key, stored)
    for (const oldest of indexes.keys()) {
      if (indexes.size <= INDEXES_KEPT) break
      // One still in RAM has no file to read it from again.
      if (!inRam.has(oldest)) indexes.delete(oldest)
    }
  }

  const readStored = (videoId: string, script: string) =>
    Effect.gen(function* () {
      const key = readyKey(videoId, script)
      const known = indexes.get(key)
      if (known !== undefined && known.render === ready.get(key)) {
        return Option.some(known)
      }
      const stored = decodeStored(
        yield* fs.readFileString(jsonPath(videoId, script)),
      )
      if (Option.isSome(stored)) rememberIndex(key, stored.value)
      return stored
    }).pipe(Effect.orElseSucceed(() => Option.none<Stored>()))

  // SAVING

  /** Finished films not on the disk yet, and where their streams are. */
  const inRam = new Map<string, { render: string; path: string }>()

  const workDirOf = (videoId: string, render: string) =>
    path.join(workRoot, `${videoId}-${render}`)
  const removeWork = (workDir: string) =>
    Effect.ignore(fs.remove(workDir, { recursive: true, force: true }))

  /** A film is there, after a restart too, once its index is. */
  const writeIndex = (videoId: string, script: string, stored: Stored) =>
    Effect.gen(function* () {
      const json = jsonPath(videoId, script)
      yield* fs.writeFileString(`${json}.part`, encodeStored(stored))
      yield* fs.rename(`${json}.part`, json)
    })

  /** Copies a finished stream to the disk, leaving it time for others. */
  const copyGently = (from: string, to: string) =>
    Effect.scoped(
      Effect.gen(function* () {
        const source = yield* fs.open(from)
        const target = yield* fs.open(to, { flag: 'w' })
        while (true) {
          const piece = yield* source.readAlloc(SAVE_PIECE)
          if (Option.isNone(piece)) return
          const started = Date.now()
          yield* target.writeAll(piece.value)
          yield* target.sync
          yield* Effect.sleep(
            Math.max(SAVE_REST_MS, SAVE_RESTS * (Date.now() - started)),
          )
        }
      }),
    )

  /** Moves a finished film from RAM to the disk; it plays on meanwhile. */
  const save = (film: {
    readonly videoId: string
    readonly script: string
    readonly workDir: string
    readonly from: string
    readonly stored: Stored
  }) =>
    Effect.gen(function* () {
      const { videoId, script } = film
      const to = streamPath(videoId, script)
      yield* copyGently(film.from, `${to}.part`)
      yield* fs.rename(`${to}.part`, to)
      yield* writeIndex(videoId, script, film.stored)
    }).pipe(
      Effect.catch(error =>
        Effect.sync(() =>
          ready.delete(readyKey(film.videoId, film.script)),
        ).pipe(
          Effect.andThen(removeFilm({ ...film, engine })),
          Effect.andThen(
            Effect.logWarning(
              'Film: could not save',
              film.videoId,
              error.message,
            ),
          ),
        ),
      ),
      Effect.ensuring(
        Effect.sync(() =>
          inRam.delete(readyKey(film.videoId, film.script)),
        ).pipe(Effect.andThen(removeWork(film.workDir))),
      ),
      Effect.andThen(evict),
      // Renders may be waiting for the room.
      Effect.andThen(Queue.offer(wake, undefined)),
    )

  // RENDERING

  const isRendering = (videoId: string, script: string) =>
    current?.videoId === videoId && current.script.key === script

  /** Its words are about to be timed, and the film with them made anew. */
  const isDraft = (videoId: string) =>
    wantsLyrics &&
    !watched.has(videoId) &&
    scripts.get(videoId)?.scripts.isDraft === true

  const needs = (videoId: string, rank: number) => {
    const script = wantedScript(videoId)
    return (
      script !== undefined &&
      // The song playing and the one after it can't wait for the words.
      (rank <= DRAFTS_TO_RANK || !isDraft(videoId)) &&
      !ready.has(readyKey(videoId, script.key)) &&
      !isRendering(videoId, script.key) &&
      Option.isNone(failures.recent(videoId))
    )
  }

  const renderOne = (song: FilmSong, state: Rendering) =>
    Effect.gen(function* () {
      const { videoId } = song
      const script = state.script.key
      const workDir = workDirOf(videoId, state.render)
      const started = Date.now()
      yield* fs.makeDirectory(workDir, { recursive: true })
      yield* Effect.logInfo(
        'Film: rendering',
        videoId,
        `rank ${state.rank}`,
        state.script.hasLyrics ? 'with its lyrics' : 'without lyrics',
      )
      const files = yield* options.prepare(song, state.script, workDir)
      const finalFile = streamPath(videoId, script)
      const seconds =
        Number((yield* fs.stat(files.pcm)).size) / PCM_BYTES_PER_SECOND
      state.streamFile =
        seconds > LONGEST_IN_RAM_SECONDS
          ? finalFile
          : path.join(workDir, 'film.h264')
      const rendered = yield* renderFilm({
        videoId,
        tools: options.tools,
        settings:
          state.rank === 0
            ? { ...settings, renderGpu: settings.urgentGpu }
            : settings,
        files,
        streamFile: state.streamFile,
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
      const stored: Stored = {
        engine,
        render: state.render,
        fps: settings.fps,
        width: settings.width,
        height: settings.height,
        keyframeEvery: settings.keyframeEvery,
        offsets: rendered.offsets,
      }
      const key = readyKey(videoId, script)
      if (state.streamFile === finalFile) {
        yield* writeIndex(videoId, script, stored)
        ready.set(key, state.render)
        yield* evict
      } else {
        // It plays from RAM until it is on the disk, in the background.
        inRam.set(key, { render: state.render, path: state.streamFile })
        rememberIndex(key, stored)
        ready.set(key, state.render)
        yield* Effect.forkIn(
          save({ videoId, script, workDir, stored, from: state.streamFile }),
          scope,
        )
      }
      const bytes = rendered.offsets.at(-1) ?? 0
      const took = (Date.now() - started) / 1000
      yield* Effect.logInfo(
        'Film rendered',
        videoId,
        `${rendered.frames} frames`,
        `${Math.round(bytes / 1024 / 1024)} MB`,
        `${took.toFixed(1)} s`,
        `${(rendered.frames / settings.fps / took).toFixed(1)}x real time`,
      )
    }).pipe(
      Effect.catchTag('PlatformError', error =>
        Effect.fail(
          new FilmError({ videoId: song.videoId, message: error.message }),
        ),
      ),
      Effect.onError(() =>
        removeFilm({
          videoId: song.videoId,
          engine,
          script: state.script.key,
        }),
      ),
      Effect.ensuring(
        Effect.suspend(() =>
          inRam.get(readyKey(song.videoId, state.script.key))?.render ===
          state.render
            ? Effect.void
            : removeWork(workDirOf(song.videoId, state.render)),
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
    )

  /** Renders the next song, or waits to be woken. */
  const step = Effect.gen(function* () {
    const next = queue.next(needs)
    if (
      Option.isNone(next) ||
      (next.value.rank > 0 && inRam.size >= UNSAVED_AT_MOST)
    ) {
      yield* Queue.take(wake)
      return
    }
    const { song, rank } = next.value
    const script = wantedScript(song.videoId)
    if (script === undefined) return
    queue.started(song.videoId)
    const state: Rendering = {
      videoId: song.videoId,
      script,
      rank,
      render: Date.now().toString(36),
      streamFile: '',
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

  // LISTENING

  const wakeListener = yield* Queue.sliding<void>(1)
  let listening:
    | { readonly videoId: string; readonly fiber: Fiber.Fiber<void> }
    | undefined

  /**
   * Times the words of the next song up that has none yet, and has its film
   * made with them. The song playing comes last: it has its film, so they
   * are for the next time it plays.
   */
  const listenToNext = Effect.gen(function* () {
    const videoId = queue.upcoming().find(isDraft)
    if (videoId === undefined) {
      yield* Queue.take(wakeListener)
      return
    }
    const fiber = yield* Effect.forkIn(options.listen(videoId), scope)
    listening = { videoId, fiber }
    yield* Fiber.await(fiber)
    listening = undefined
    const before = scripts.get(videoId)?.scripts
    if (before === undefined) return
    yield* replan(videoId)
    if (scripts.get(videoId)?.scripts.isDraft === true) {
      // Nothing came of it, and nothing says why: not again and again.
      yield* Effect.sleep(LISTEN_AGAIN_AFTER)
    } else if (queue.rankOf(videoId) !== undefined) {
      drafts.set(videoId, before)
    }
  })
  yield* Effect.forkIn(Effect.forever(listenToNext), scope)

  /**
   * Wakes the render fiber, and stops a render of a song up next when a
   * more urgent one is waiting: its partial film goes, and it is rendered
   * again in its turn. A render whose script is no longer wanted gives way
   * to anything.
   */
  const reconsider = Effect.gen(function* () {
    if (current !== undefined) {
      current.rank =
        wantedScript(current.videoId)?.key === current.script.key
          ? (queue.rankOf(current.videoId) ?? current.rank)
          : Infinity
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

  const film = (
    videoId: string,
    from: number,
    lyrics: boolean,
  ): Effect.Effect<FilmAnswer> =>
    Effect.gen(function* () {
      // Asked for from its start, it plays anew, by its latest plan.
      if (from === 0) watched.delete(videoId)
      const latest = yield* scriptsOf(videoId)
      wantsLyrics = lyrics
      const draft = drafts.get(videoId)
      if (
        from === 0 &&
        lyrics &&
        draft !== undefined &&
        !ready.has(readyKey(videoId, latest.withLyrics.key)) &&
        ready.has(readyKey(videoId, draft.withLyrics.key))
      ) {
        watched.set(videoId, draft)
      }
      const both = watched.get(videoId) ?? latest
      const script = lyrics ? both.withLyrics : both.bare
      const base = {
        videoId,
        engine,
        fps: settings.fps,
        width: settings.width,
        height: settings.height,
        keyframeEvery: settings.keyframeEvery,
        lyrics: script.hasLyrics,
      }
      if (ready.has(readyKey(videoId, script.key))) {
        const stored = yield* readStored(videoId, script.key)
        if (Option.isSome(stored)) {
          yield* Effect.ignore(
            fs.utimes(jsonPath(videoId, script.key), new Date(), new Date()),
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
            streamPath: streamPathFor(videoId, engine, script.key, render),
          })
        }
        ready.delete(readyKey(videoId, script.key))
      }
      const rendering = current
      if (rendering !== undefined && isRendering(videoId, script.key)) {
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
          streamPath: streamPathFor(
            videoId,
            engine,
            script.key,
            rendering.render,
          ),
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
        streamPath: streamPathFor(videoId, engine, script.key, ''),
      })
    })

  const stream = (asked: {
    readonly videoId: string
    readonly engine: string
    readonly script: string
    readonly render: string
  }) =>
    Effect.gen(function* () {
      const { videoId, script, render } = asked
      if (asked.engine !== engine) return Option.none<FilmStream>()
      if (ready.get(readyKey(videoId, script)) !== render) {
        const rendering = current
        return rendering !== undefined &&
          isRendering(videoId, script) &&
          rendering.render === render &&
          rendering.streamFile !== ''
          ? Option.some<FilmStream>({
              path: rendering.streamFile,
              size: rendering.readyBytes,
              isComplete: false,
            })
          : Option.none<FilmStream>()
      }
      const stored = yield* readStored(videoId, script)
      return Option.map(stored, saved => ({
        path:
          inRam.get(readyKey(videoId, script))?.path ??
          streamPath(videoId, script),
        size: saved.offsets.at(-1) ?? 0,
        isComplete: true,
      }))
    })

  const plan = (source: string, songs: ReadonlyArray<FilmSong>) =>
    Effect.gen(function* () {
      const valid = songs.filter(song => VIDEO_ID.test(song.videoId))
      const before = current
      const wasQueued =
        before !== undefined && queue.upcoming().includes(before.videoId)
      queue.plan(source, valid)
      if (wasQueued && queue.rankOf(before.videoId) === undefined) {
        before.rank = Math.max(before.rank, SKIPPED_RANK)
      }
      for (const videoId of watched.keys()) {
        if (queue.rankOf(videoId) !== 0) watched.delete(videoId)
      }
      for (const videoId of drafts.keys()) {
        if (queue.rankOf(videoId) === undefined) drafts.delete(videoId)
      }
      if (
        listening !== undefined &&
        queue.rankOf(listening.videoId) === undefined
      ) {
        yield* Effect.forkIn(Fiber.interrupt(listening.fiber), scope)
      }
      yield* reconsider
      // A song can be rendered once its script is known: each wakes the
      // render fiber as it is.
      yield* Effect.forkIn(
        Effect.forEach(
          valid,
          song =>
            scriptsOf(song.videoId).pipe(
              Effect.andThen(reconsider),
              Effect.andThen(Queue.offer(wakeListener, undefined)),
            ),
          { concurrency: 'unbounded', discard: true },
        ),
        scope,
      )
    })

  /** Whether the TV may be showing the film of this script now. */
  const isWatched = (videoId: string, script: FilmScript) =>
    queue.rankOf(videoId) === 0 &&
    (ready.has(readyKey(videoId, script.key)) ||
      (isRendering(videoId, script.key) && (current?.starts.length ?? 0) > 0))

  const replan = (videoId: string | null) =>
    Effect.gen(function* () {
      planned++
      const changed = videoId === null ? [...scripts.keys()] : [videoId]
      for (const id of changed) {
        const before = wantedScript(id)
        const known = scripts.get(id)
        if (
          before !== undefined &&
          known !== undefined &&
          !watched.has(id) &&
          isWatched(id, before)
        ) {
          watched.set(id, known.scripts)
        }
        drafts.delete(id)
        if (queue.rankOf(id) === undefined) scripts.delete(id)
        else yield* scriptsOf(id, true)
      }
      yield* reconsider
      yield* Queue.offer(wakeListener, undefined)
    })

  return SongFilm.of({
    // Video IDs name files here, and come from any client.
    film: (videoId, from, lyrics) =>
      VIDEO_ID.test(videoId)
        ? film(videoId, Math.max(0, Math.floor(from)), lyrics)
        : Effect.succeed({ _tag: 'Failed', message: 'not a video ID' }),
    stream: asked =>
      VIDEO_ID.test(asked.videoId)
        ? stream(asked)
        : Effect.succeed(Option.none()),
    plan,
    replan,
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
    const timedLyrics = yield* TimedLyrics
    const visualPlans = yield* VisualPlans
    const wordTimes = yield* WordTimes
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
      urgentGpu: yield* Config.Int('FILM_URGENT_GPU').pipe(
        Config.withDefault(0),
      ),
      encodeGpu: yield* Config.Int('FILM_ENCODE_GPU').pipe(
        Config.withDefault(0),
      ),
      encoder: 'nvenc',
      cq: yield* Config.Number('FILM_CQ').pipe(Config.withDefault(20)),
      maxMbps: yield* Config.Number('FILM_MAX_MBPS').pipe(
        Config.withDefault(14),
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

    /** The song's timed lyrics, if a few seconds find them. */
    const linesOf = (videoId: string) =>
      youTubeMusic.getSong(videoId).pipe(
        Effect.flatMap(timedLyrics.withTimedLines),
        Effect.map(details =>
          details.maybeLyrics.pipe(
            Option.flatMap(lyrics => lyrics.maybeLines),
            Option.getOrElse((): ReadonlyArray<LyricLine> => []),
          ),
        ),
        Effect.orElseSucceed((): ReadonlyArray<LyricLine> => []),
      )

    /** The song's plan and its lyrics, the words timed as far as known. */
    const direct = (videoId: string) =>
      Effect.gen(function* () {
        const lines = yield* linesOf(videoId)
        const timed = yield* wordTimes.known(videoId, lines)
        return filmScripts(
          Option.getOrElse(timed, () => lines),
          yield* visualPlans.planFor(videoId),
          Option.isNone(timed),
        )
      })

    const listen = (videoId: string) =>
      Effect.flatMap(linesOf(videoId), lines =>
        wordTimes.listen(videoId, lines),
      )

    const prepare: PrepareFilm = (song, script, workDir) =>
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
        yield* fs.writeFileString(at('script.json'), script.json)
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
          script: at('script.json'),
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
    // The user's own RAM disk. Two servers on this machine (one being tried
    // out) each clear theirs as they start, so it is named for the films'.
    const runtime = yield* Config.option(Config.String('XDG_RUNTIME_DIR'))
    const workDirectory = yield* Config.String('FILM_WORK_DIR').pipe(
      Config.withDefault(
        Option.match(runtime, {
          onNone: () => path.join(directory, 'work'),
          onSome: ram =>
            path.join(
              ram,
              `music-film-${createHash('sha256').update(directory).digest('hex').slice(0, 8)}`,
            ),
        }),
      ),
    )
    return yield* makeSongFilm({
      directory,
      workDirectory,
      maxBytes,
      tools: { renderer, ffmpeg },
      settings,
      engine,
      direct,
      listen,
      prepare,
    }).pipe(
      Effect.provideService(FileSystem.FileSystem, fs),
      Effect.provideService(Path.Path, path),
      Effect.provideService(ChildProcessSpawner.ChildProcessSpawner, spawner),
    )
  }),
)
