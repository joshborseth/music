import {
  Array,
  Config,
  Context,
  Duration,
  Effect,
  FileSystem,
  Layer,
  Option,
  Order,
  Path,
  Queue,
  Schema,
  Scope,
} from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'
import sharp from 'sharp'

import { Tv } from '@music/shared'

import { SongAnalysis } from '../analysis/service.ts'
import { AudioStore } from '../audioStore.ts'
import { makeFailureMemory } from '../background.ts'
import { depthKey } from '../depth/service.ts'
import { SongMontage } from '../montage/service.ts'
import { PlaylistStore } from '../playlists/store.ts'
import {
  KEYFRAME_EVERY,
  STAGE_FPS,
  STAGE_HEIGHT,
  STAGE_WIDTH,
  StageError,
  type StageTools,
  renderStage,
} from './render.ts'

/*
 * Each song's concert stage for the TV: rendered once in Blender
 * (`render.ts`, `stage.py`), about three quarters of an hour of the box's
 * GPU a song, so always ahead of time. One song at a time, in the
 * background: the songs a TV will play soon first (`warm`, from the
 * prefetcher), then the most played songs, then the latest played. A
 * finished stage is kept on disk under a size cap, the least recently
 * shown dropped first; a render made by an older `STAGE_VERSION` is made
 * again once every song has a current one. Until a song's stage is ready
 * the TV shows its live visuals.
 */

/** Changes when stages are drawn differently, so old ones are drawn again. */
export const STAGE_VERSION = 2
/** A song whose render failed is not tried again for this long. */
const FAILURE_RETRY_MS = 6 * 60 * 60 * 1000
const FAILURES_KEPT = 500
/** Songs a TV will play soon, waiting to be rendered, at most. */
const SOON_AT_MOST = 24
/** With nothing to render, the history is looked at again after this long. */
const IDLE = Duration.minutes(15)
/** The longest a render may take. */
const RENDER_TIMEOUT = Duration.hours(5)
/** Played songs the background goes through. */
const HISTORY_SONGS = 400
/** A work folder untouched this long belongs to no render, and goes. */
const STALE_WORK_MS = 7 * 24 * 60 * 60 * 1000
const DEFAULT_MAX_BYTES = 40 * 1024 * 1024 * 1024
const EVICT_TO_FRACTION = 0.9
const COVER_TIMEOUT = Duration.seconds(15)

const Stored = Schema.Struct({ version: Schema.Number, stage: Tv.TvStage })
const StoredJson = Schema.fromJsonString(Schema.toCodecJson(Stored))
const decodeStored = Schema.decodeUnknownOption(StoredJson)
const encodeStored = Schema.encodeSync(StoredJson)

/** The stage saved in a stage file's text, whatever version drew it. */
export const storedOf = (text: string): Option.Option<Tv.TvStage> =>
  Option.map(decodeStored(text), stored => stored.stage)

export const streamPathFor = (videoId: string, version: number): string =>
  `/tv/stage.h264?videoId=${encodeURIComponent(videoId)}&v=${version}`

/** A song to render, and its cover. */
export interface StageSong {
  readonly videoId: string
  readonly artworkUrl: string
}

/**
 * The next song to render: the first of `soon`, then of `history`, that
 * has no stage of this version and hasn't failed lately.
 */
export const nextToRender = (
  soon: ReadonlyArray<StageSong>,
  history: ReadonlyArray<StageSong>,
  needs: (videoId: string) => boolean,
): Option.Option<StageSong> =>
  Array.findFirst([...soon, ...history], song => needs(song.videoId))

/** A file in the stage folder: a stage's, or neither. */
export const stageFileOf = (name: string): Option.Option<string> =>
  Option.fromNullishOr(/^(.+)\.(?:json|h264)$/u.exec(name)?.[1])

export class SongStage extends Context.Service<
  SongStage,
  {
    /** The song's stage, if one is rendered. */
    readonly stage: (
      videoId: string,
    ) => Effect.Effect<Option.Option<Tv.TvStage>>
    /** The file of the song's stream, if its stage is rendered. */
    readonly streamFile: (
      videoId: string,
    ) => Effect.Effect<Option.Option<string>>
    /** Render the song soon, unless its stage is current. */
    readonly warm: (song: StageSong) => Effect.Effect<void>
  }
>()('music/SongStage') {}

/** The largest of a song's covers. */
interface Artwork {
  readonly url: string
  readonly width: number
}
const byWidth = Order.mapInput(
  Order.Number,
  (artwork: Artwork) => artwork.width,
)
const largestArtwork = (
  artwork: ReadonlyArray<Artwork>,
): Option.Option<string> =>
  Option.map(Array.last(Array.sort(artwork, byWidth)), largest => largest.url)

export const SongStageLive = Layer.effect(SongStage)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const analysis = yield* SongAnalysis
    const audioStore = yield* AudioStore
    const songMontage = yield* SongMontage
    const playlists = yield* PlaylistStore
    const scope = yield* Scope.Scope
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const directory = yield* Config.String('STAGE_DIR').pipe(
      Config.withDefault(path.join(home, '.cache', 'music', 'stage')),
    )
    const maxBytes = yield* Config.Number('STAGE_CACHE_MAX_BYTES').pipe(
      Config.withDefault(DEFAULT_MAX_BYTES),
    )
    const rendering = yield* Config.Boolean('STAGE_RENDER').pipe(
      Config.withDefault(true),
    )
    const tools: StageTools = {
      blender: yield* Config.String('BLENDER_PATH').pipe(
        Config.withDefault('blender'),
      ),
      ffmpeg: yield* Config.String('FFMPEG_PATH').pipe(
        Config.withDefault('ffmpeg'),
      ),
      ffprobe: yield* Config.String('FFPROBE_PATH').pipe(
        Config.withDefault('ffprobe'),
      ),
      ytDlp: yield* Config.String('YTDLP_PATH').pipe(
        Config.withDefault('yt-dlp'),
      ),
      jsRuntime: yield* Config.String('YTDLP_JS_RUNTIME').pipe(
        Config.withDefault('bun'),
      ),
    }
    const workRoot = path.join(directory, 'work')
    yield* fs.makeDirectory(workRoot, { recursive: true }).pipe(Effect.orDie)

    const jsonPath = (videoId: string) =>
      path.join(directory, `${videoId}.json`)
    const streamPath = (videoId: string) =>
      path.join(directory, `${videoId}.h264`)
    const workDir = (videoId: string) =>
      path.join(workRoot, `${videoId}-v${STAGE_VERSION}`)

    // DISK

    /** Each song's stage on disk, by the version that drew it. */
    const versions = new Map<string, number>()
    const readStored = (videoId: string) =>
      fs.readFileString(jsonPath(videoId)).pipe(
        Effect.map(storedOf),
        Effect.orElseSucceed(() => Option.none<Tv.TvStage>()),
      )

    const evict = Effect.gen(function* () {
      const names = yield* fs.readDirectory(directory)
      const sized = new Map<string, { size: number; usedAt: number }>()
      for (const name of names) {
        const maybeId = stageFileOf(name)
        if (Option.isNone(maybeId)) continue
        const info = yield* Effect.option(fs.stat(path.join(directory, name)))
        if (Option.isNone(info)) continue
        const before = sized.get(maybeId.value) ?? { size: 0, usedAt: 0 }
        sized.set(maybeId.value, {
          size: before.size + Number(info.value.size),
          usedAt: name.endsWith('.json')
            ? Option.match(info.value.mtime, {
                onNone: () => 0,
                onSome: date => date.getTime(),
              })
            : before.usedAt,
        })
      }
      let total = 0
      for (const entry of sized.values()) total += entry.size
      if (total <= maxBytes) return
      const oldestFirst = [...sized.entries()].sort(
        ([, a], [, b]) => a.usedAt - b.usedAt,
      )
      for (const [videoId, entry] of oldestFirst) {
        if (total <= maxBytes * EVICT_TO_FRACTION) break
        yield* Effect.ignore(fs.remove(jsonPath(videoId)))
        yield* Effect.ignore(fs.remove(streamPath(videoId)))
        versions.delete(videoId)
        total -= entry.size
        yield* Effect.logInfo('Stage: dropped to keep under the cap', videoId)
      }
    }).pipe(Effect.ignore)

    // What is on disk now, and work folders nothing will finish.
    yield* Effect.gen(function* () {
      for (const name of yield* fs.readDirectory(directory)) {
        if (!name.endsWith('.json')) continue
        const videoId = name.slice(0, -'.json'.length)
        const text = yield* fs.readFileString(path.join(directory, name))
        Option.match(decodeStored(text), {
          onNone: () => undefined,
          onSome: stored => versions.set(videoId, stored.version),
        })
      }
      for (const name of yield* fs.readDirectory(workRoot)) {
        const dir = path.join(workRoot, name)
        const info = yield* fs.stat(dir)
        const usedAt = Option.match(info.mtime, {
          onNone: () => 0,
          onSome: date => date.getTime(),
        })
        if (
          !name.endsWith(`-v${STAGE_VERSION}`) ||
          Date.now() - usedAt > STALE_WORK_MS
        ) {
          yield* Effect.ignore(fs.remove(dir, { recursive: true }))
        }
      }
    }).pipe(Effect.ignore)

    const stage = (videoId: string) =>
      Effect.gen(function* () {
        const stored = yield* readStored(videoId)
        if (Option.isSome(stored)) {
          yield* Effect.ignore(
            fs.utimes(jsonPath(videoId), new Date(), new Date()),
          )
        }
        return stored
      })

    const streamFile = (videoId: string) =>
      Effect.gen(function* () {
        if (!versions.has(videoId)) return Option.none<string>()
        const file = streamPath(videoId)
        return (yield* fs.exists(file).pipe(Effect.orElseSucceed(() => false)))
          ? Option.some(file)
          : Option.none<string>()
      })

    // RENDERING

    const failures = makeFailureMemory<StageError>({
      retryMs: () => FAILURE_RETRY_MS,
      now: () => Date.now(),
      capacity: FAILURES_KEPT,
    })
    const needs = (videoId: string) =>
      versions.get(videoId) !== STAGE_VERSION &&
      Option.isNone(failures.recent(videoId))
    /** Songs a TV will play soon, the latest asked for last. */
    const soon = new Map<string, StageSong>()
    const wake = yield* Queue.sliding<void>(1)

    const coverJpeg = (song: StageSong) =>
      Effect.tryPromise({
        try: async signal => {
          const url = Option.getOrElse(depthKey(song.artworkUrl), () => {
            throw new Error('not an artwork URL')
          })
          const response = await fetch(url, { signal })
          if (!response.ok) throw new Error(`HTTP ${response.status}`)
          const jpeg = await sharp(new Uint8Array(await response.arrayBuffer()))
            .resize(544, 544, { fit: 'cover' })
            .jpeg({ quality: 92 })
            .toBuffer()
          return new Uint8Array(jpeg.buffer, jpeg.byteOffset, jpeg.length)
        },
        catch: error => `the cover: ${String(error)}`,
      }).pipe(
        Effect.timeoutOrElse({
          duration: COVER_TIMEOUT,
          orElse: () => Effect.fail('the cover timed out'),
        }),
      )

    const render = (song: StageSong) =>
      Effect.gen(function* () {
        const { videoId } = song
        const fail = (message: string) =>
          new StageError({ videoId, reason: 'Failed', message })
        const started = Date.now()
        yield* Effect.logInfo('Stage: rendering', videoId)
        const songAnalysis = yield* analysis
          .analysis(videoId)
          .pipe(Effect.mapError(error => fail(error.message)))
        const source = yield* audioStore
          .open(videoId)
          .pipe(Effect.mapError(error => fail(error.message)))
        if (source._tag !== 'Stored') {
          yield* audioStore
            .ensure(videoId)
            .pipe(Effect.mapError(error => fail(error.message)))
        }
        const stored = yield* audioStore.open(videoId).pipe(
          Effect.mapError(error => fail(error.message)),
          Effect.flatMap(again =>
            again._tag === 'Stored'
              ? Effect.succeed(again.path)
              : Effect.fail(fail('the song is not on disk')),
          ),
        )
        const montage = yield* songMontage.montage(videoId).pipe(
          Effect.flatMap(made =>
            Effect.map(songMontage.atlasFile(videoId), file =>
              Option.map(file, atlasFile => ({ montage: made, atlasFile })),
            ),
          ),
          Effect.orElseSucceed(() => Option.none()),
        )
        const cover = yield* coverJpeg(song).pipe(Effect.mapError(fail))
        const dir = workDir(videoId)
        const rendered = yield* renderStage(
          {
            videoId,
            analysis: songAnalysis,
            cover,
            songAudio: stored,
            montage,
          },
          dir,
          tools,
        ).pipe(
          Effect.provideService(FileSystem.FileSystem, fs),
          Effect.provideService(Path.Path, path),
          Effect.provideService(
            ChildProcessSpawner.ChildProcessSpawner,
            spawner,
          ),
          Effect.timeoutOrElse({
            duration: RENDER_TIMEOUT,
            orElse: () => Effect.fail(fail('the render timed out')),
          }),
        )
        const saved: Tv.TvStage = {
          videoId,
          version: STAGE_VERSION,
          fps: STAGE_FPS,
          width: STAGE_WIDTH,
          height: STAGE_HEIGHT,
          keyframeEvery: KEYFRAME_EVERY,
          offsets: rendered.offsets,
          streamPath: streamPathFor(videoId, STAGE_VERSION),
        }
        // The stream first, then its JSON: a stage is there while its JSON is.
        yield* Effect.ignore(fs.remove(jsonPath(videoId)))
        yield* fs.rename(rendered.stream, streamPath(videoId))
        yield* fs.writeFileString(
          jsonPath(videoId),
          encodeStored({ version: STAGE_VERSION, stage: saved }),
        )
        versions.set(videoId, STAGE_VERSION)
        yield* Effect.ignore(fs.remove(dir, { recursive: true }))
        const size = Number((yield* fs.stat(streamPath(videoId))).size)
        yield* Effect.logInfo(
          'Stage rendered',
          videoId,
          `${Math.round(size / 1024 / 1024)} MB`,
          `${((Date.now() - started) / 60_000).toFixed(1)} min`,
        )
        yield* evict
      }).pipe(
        Effect.catchTag('PlatformError', error =>
          Effect.fail(
            new StageError({
              videoId: song.videoId,
              reason: 'Failed',
              message: error.message,
            }),
          ),
        ),
        Effect.tapError(error =>
          Effect.sync(() => failures.remember(song.videoId, error)).pipe(
            Effect.andThen(
              Effect.logWarning(
                'Stage: render failed',
                song.videoId,
                error.message,
              ),
            ),
          ),
        ),
        Effect.ignore,
      )

    /** The played songs the background goes through: most played, then latest. */
    const history = playlists.mostPlayed(HISTORY_SONGS).pipe(
      Effect.zip(playlists.recentlyPlayed(HISTORY_SONGS)),
      Effect.map(([most, latest]) =>
        Array.dedupeWith(
          Array.getSomes(
            [...most.map(played => played.song), ...latest].map(song =>
              Option.map(largestArtwork(song.artwork), artworkUrl => ({
                videoId: song.videoId,
                artworkUrl,
              })),
            ),
          ),
          (a, b) => a.videoId === b.videoId,
        ),
      ),
      Effect.orElseSucceed((): ReadonlyArray<StageSong> => []),
    )

    const blenderWorks = Effect.gen(function* () {
      const handle = yield* spawner.spawn(
        ChildProcess.make(tools.blender, ['--version']),
      )
      return (yield* handle.exitCode) === 0
    }).pipe(
      Effect.scoped,
      Effect.orElseSucceed(() => false),
    )

    const loop = Effect.gen(function* () {
      if (!(yield* blenderWorks)) {
        yield* Effect.logWarning(
          'Stage: no Blender, so the TV keeps its live visuals',
          tools.blender,
        )
        return
      }
      while (true) {
        const next = nextToRender([...soon.values()], yield* history, needs)
        if (Option.isNone(next)) {
          yield* Queue.take(wake).pipe(Effect.timeoutOption(IDLE))
          continue
        }
        soon.delete(next.value.videoId)
        yield* render(next.value)
      }
    })
    if (rendering) yield* Effect.forkIn(loop, scope)

    const warm = (song: StageSong) =>
      Effect.suspend(() => {
        if (!rendering || !needs(song.videoId)) return Effect.void
        soon.delete(song.videoId)
        while (soon.size >= SOON_AT_MOST) {
          const oldest = soon.keys().next()
          if (oldest.done === true) break
          soon.delete(oldest.value)
        }
        soon.set(song.videoId, song)
        return Effect.asVoid(Queue.offer(wake, undefined))
      })

    return SongStage.of({ stage, streamFile, warm })
  }),
)
