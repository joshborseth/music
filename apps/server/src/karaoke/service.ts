import {
  Config,
  Context,
  Duration,
  Effect,
  FileSystem,
  Layer,
  Option,
  Path,
  Queue,
  Schedule,
  Schema,
  Scope,
  Stream,
} from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'
import { fileURLToPath } from 'node:url'

import { Tv } from '@music/shared'

import { VIDEO_ID } from '../audio.ts'
import { AudioStore } from '../audioStore.ts'
import { makeFailureMemory } from '../background.ts'
import { type KaraokePart, makeKaraokeCache } from './cache.ts'
import { KARAOKE_MODEL, checkKaraokeModel } from './model.ts'
import { type PitchTrack, pitchTrackOf } from './track.ts'

/*
 * Karaoke tracks: each song's instrumental and its vocals, separated by
 * HT-Demucs (`runner.ts`) and kept on disk (`cache.ts`). The TV, while its
 * Karaoke mode is on, hands over the songs it will play, the one playing
 * first (`prepare`), and asks again every few seconds for how far they are;
 * one worker separates them in that order, one song at a time. The list
 * lapses when the TV stops asking, so a TV switched off doesn't keep the
 * box busy.
 *
 * A song takes about two to five minutes and 2.4 GB at its peak, so the
 * runner goes at the lowest priority, waits until the box has the memory
 * free, and never runs twice at once. Without the model (it was never
 * exported, or its hash is wrong) every song reads `Unavailable`, and the
 * TV leaves its Karaoke mode out.
 */

/** Songs from the TV's list that are separated ahead, the one playing first. */
export const PLAN_SONGS = 4
/** The TV's list lapses when it hasn't asked for this long. */
const PLAN_TTL_MS = 3 * 60 * 1000
/** A song that failed is not tried again for this long. */
const FAILURE_RETRY_MS = 30 * 60 * 1000
const FAILURES_KEPT = 200
/** Without the model, it is looked for again after this long. */
const MODEL_RETRY_MS = 10 * 60 * 1000
/** The longest the song's download may take before separating it. */
const AUDIO_WAIT = Duration.minutes(3)
const STORED_POLL = Duration.seconds(1)
/** The longest one song's separation may take: a 15-minute song on a busy box. */
const RUN_TIMEOUT = Duration.minutes(40)
/**
 * The memory the box must have free before a song starts: the runner's
 * 2.4 GB peak, the song itself, and room for everything else.
 */
const DEFAULT_MIN_FREE_BYTES = 4 * 1024 * 1024 * 1024
const MEMORY_POLL = Duration.seconds(15)
/** Enough for a few hundred songs; the HDD has room. */
const DEFAULT_MAX_BYTES = 4 * 1024 * 1024 * 1024

export class KaraokeError extends Schema.TaggedError<KaraokeError>()(
  'KaraokeError',
  {
    videoId: Schema.String,
    /** `NoModel`: no separation model here; `AudioUnavailable`; `Failed`: ours. */
    reason: Schema.Literals(['NoModel', 'AudioUnavailable', 'Failed']),
    message: Schema.String,
  },
) {}

export class Karaoke extends Context.Service<
  Karaoke,
  {
    /**
     * Get these songs ready, the one playing first, replacing the last
     * list; answers how far each is.
     */
    readonly prepare: (
      videoIds: ReadonlyArray<string>,
    ) => Effect.Effect<ReadonlyArray<Tv.TvKaraokeTrack>>
    /** A made track's file, when the song has one. */
    readonly file: (
      videoId: string,
      part: KaraokePart,
    ) => Effect.Effect<Option.Option<{ path: string; size: number }>>
    /** A made track's vocal pitch track, for its chart. */
    readonly pitchTrack: (
      videoId: string,
    ) => Effect.Effect<Option.Option<PitchTrack>>
  }
>()('music/Karaoke') {}

/** The song being separated, and how far it is (0 to 1). */
export interface Working {
  readonly videoId: string
  readonly progress: number
}

/** What the worker knows of a song, for its status. */
export interface SongFacts {
  readonly videoId: string
  readonly isReady: boolean
  readonly maybeWorking: Option.Option<Working>
  readonly maybeFailure: Option.Option<KaraokeError>
  /** Why there is no model, when there is none. */
  readonly maybeNoModel: Option.Option<string>
}

/** A song's status for the TV. */
export const statusOf = (facts: SongFacts): Tv.TvKaraokeTrack => {
  const { videoId } = facts
  if (facts.isReady) {
    return { videoId, state: 'Ready', progress: 1, message: null }
  }
  if (Option.isSome(facts.maybeNoModel)) {
    return {
      videoId,
      state: 'Unavailable',
      progress: 0,
      message: facts.maybeNoModel.value,
    }
  }
  if (
    Option.isSome(facts.maybeWorking) &&
    facts.maybeWorking.value.videoId === videoId
  ) {
    return {
      videoId,
      state: 'Separating',
      progress: facts.maybeWorking.value.progress,
      message: null,
    }
  }
  if (Option.isSome(facts.maybeFailure)) {
    return {
      videoId,
      state: 'Failed',
      progress: 0,
      message: facts.maybeFailure.value.message,
    }
  }
  return { videoId, state: 'Queued', progress: 0, message: null }
}

/** The TV's list as the worker keeps it: valid ids, each once, at most `PLAN_SONGS`. */
export const planOf = (videoIds: ReadonlyArray<string>): Array<string> =>
  [...new Set(videoIds.filter(videoId => VIDEO_ID.test(videoId)))].slice(
    0,
    PLAN_SONGS,
  )

/** `progress <done> <total>` from the runner's log, as 0 to 1. */
export const progressOf = (line: string): Option.Option<number> => {
  const match = /^progress (\d+) (\d+)$/.exec(line.trim())
  if (match === null) return Option.none()
  const done = Number(match[1])
  const total = Number(match[2])
  return total > 0 ? Option.some(Math.min(1, done / total)) : Option.none()
}

/**
 * The bytes the box can spare from `/proc/meminfo`: what is available now
 * plus half the free swap (zram, which costs CPU to fill). None when the
 * file says neither.
 */
export const spareBytes = (meminfo: string): Option.Option<number> => {
  const field = (name: string) => {
    const match = new RegExp(`^${name}:\\s+(\\d+) kB$`, 'm').exec(meminfo)
    return match === null ? undefined : Number(match[1]) * 1024
  }
  const available = field('MemAvailable')
  if (available === undefined) return Option.none()
  return Option.some(available + (field('SwapFree') ?? 0) / 2)
}

export const KaraokeLive = Layer.effect(Karaoke)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const store = yield* AudioStore
    const scope = yield* Scope.Scope
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const directory = yield* Config.String('KARAOKE_CACHE_DIR').pipe(
      Config.withDefault(path.join(home, '.cache', 'music', 'karaoke')),
    )
    const maxBytes = yield* Config.Number('KARAOKE_CACHE_MAX_BYTES').pipe(
      Config.withDefault(DEFAULT_MAX_BYTES),
    )
    const modelPath = yield* Config.String('KARAOKE_MODEL_PATH').pipe(
      Config.withDefault(
        path.join(
          home,
          '.local',
          'share',
          'music',
          'models',
          KARAOKE_MODEL.fileName,
        ),
      ),
    )
    const minFreeBytes = yield* Config.Number('KARAOKE_MIN_FREE_BYTES').pipe(
      Config.withDefault(DEFAULT_MIN_FREE_BYTES),
    )
    const ffmpeg = yield* Config.String('FFMPEG_PATH').pipe(
      Config.withDefault('ffmpeg'),
    )
    yield* fs.makeDirectory(directory, { recursive: true }).pipe(Effect.orDie)
    const cache = makeKaraokeCache(fs, path, directory, maxBytes)
    // No run is going yet, so every `.part` folder is a leftover.
    yield* Effect.forkIn(cache.evict(true), scope)

    let plan: Array<string> = []
    let planAt = 0
    let maybeWorking = Option.none<Working>()
    let model:
      | { readonly ready: true }
      | { readonly missing: string; readonly at: number } = {
      missing: 'The separation model has not been checked yet',
      at: Number.NEGATIVE_INFINITY,
    }
    const failures = makeFailureMemory<KaraokeError>({
      retryMs: () => FAILURE_RETRY_MS,
      now: () => Date.now(),
      capacity: FAILURES_KEPT,
    })
    const wake = yield* Queue.sliding<void>(1)

    const failure =
      (videoId: string, reason: KaraokeError['reason']) => (message: string) =>
        new KaraokeError({ videoId, reason, message })

    /** The model's path once it checks out, looked at again now and then while it doesn't. */
    const checkedModel = Effect.gen(function* () {
      if ('ready' in model) return Option.some(modelPath)
      if (Date.now() - model.at < MODEL_RETRY_MS) return Option.none<string>()
      return yield* checkKaraokeModel(modelPath).pipe(
        Effect.tap(() =>
          Effect.sync(() => {
            model = { ready: true }
          }),
        ),
        Effect.map(Option.some),
        Effect.catchTag('ModelError', error =>
          Effect.logWarning('No karaoke on the TV', error.message).pipe(
            Effect.andThen(
              Effect.sync(() => {
                model = { missing: error.message, at: Date.now() }
              }),
            ),
            Effect.as(Option.none<string>()),
          ),
        ),
      )
    })
    const noModel = () =>
      'ready' in model || !Number.isFinite(model.at)
        ? Option.none<string>()
        : Option.some(model.missing)

    const planIsFresh = () => Date.now() - planAt < PLAN_TTL_MS

    /** The song's file on disk, downloading it first if needed. */
    const songFile = (videoId: string) =>
      store.ensure(videoId).pipe(
        Effect.timeoutOrElse({
          duration: AUDIO_WAIT,
          orElse: () =>
            Effect.fail(
              failure(
                videoId,
                'AudioUnavailable',
              )('The song took too long to download'),
            ),
        }),
        Effect.andThen(
          store.open(videoId).pipe(
            Effect.flatMap(source =>
              source._tag === 'Stored'
                ? Effect.succeed(source.path)
                : Effect.fail(
                    failure(
                      videoId,
                      'AudioUnavailable',
                    )('The song is not on disk yet'),
                  ),
            ),
            Effect.retry({ schedule: Schedule.spaced(STORED_POLL), times: 30 }),
          ),
        ),
        Effect.catchTag('AudioUnavailableError', error =>
          Effect.fail(failure(videoId, 'AudioUnavailable')(error.message)),
        ),
      )

    /** Waits until the box can spare the runner's memory. */
    const roomToRun = Effect.gen(function* () {
      let isLogged = false
      while (true) {
        const spare = yield* fs.readFileString('/proc/meminfo').pipe(
          Effect.map(spareBytes),
          Effect.orElseSucceed(() => Option.none<number>()),
        )
        if (Option.isNone(spare) || spare.value >= minFreeBytes) return
        if (!isLogged) {
          yield* Effect.logInfo(
            `Karaoke waits for memory: ${Math.round(spare.value / 2 ** 20)} MB to spare, ${Math.round(minFreeBytes / 2 ** 20)} MB needed`,
          )
          isLogged = true
        }
        yield* Effect.sleep(MEMORY_POLL)
      }
    })

    /** Runs the separation in its own process, at the lowest priority. */
    const runSeparation = (videoId: string, model: string, song: string) =>
      Effect.gen(function* () {
        const runner = fileURLToPath(new URL('./runner.ts', import.meta.url))
        const handle = yield* spawner.spawn(
          ChildProcess.make('nice', [
            '-n',
            '19',
            process.execPath,
            runner,
            model,
            song,
            cache.partFolder(videoId),
            ffmpeg,
          ]),
        )
        const log: Array<string> = []
        const [, exitCode] = yield* Effect.all(
          [
            handle.stderr.pipe(
              Stream.decodeText,
              Stream.splitLines,
              Stream.runForEach(line =>
                Effect.sync(() => {
                  Option.match(progressOf(line), {
                    onNone: () => {
                      log.push(line)
                    },
                    onSome: progress => {
                      maybeWorking = Option.some({ videoId, progress })
                    },
                  })
                }),
              ),
            ),
            handle.exitCode,
            Stream.runDrain(handle.stdout),
          ],
          { concurrency: 'unbounded' },
        )
        if (exitCode !== 0) {
          return yield* failure(
            videoId,
            'Failed',
          )(
            `The separation exited ${exitCode}: ${log.join('\n').trim().slice(-300)}`,
          )
        }
      }).pipe(
        Effect.scoped,
        Effect.catchTag('PlatformError', error =>
          Effect.fail(failure(videoId, 'Failed')(error.message)),
        ),
        Effect.timeoutOrElse({
          duration: RUN_TIMEOUT,
          orElse: () =>
            Effect.fail(
              failure(videoId, 'Failed')('The separation took too long'),
            ),
        }),
      )

    const separate = (videoId: string, model: string) =>
      Effect.gen(function* () {
        const started = Date.now()
        const song = yield* songFile(videoId)
        yield* roomToRun
        yield* cache.dropPart(videoId)
        yield* fs
          .makeDirectory(cache.partFolder(videoId), { recursive: true })
          .pipe(
            Effect.mapError(error => failure(videoId, 'Failed')(error.message)),
          )
        maybeWorking = Option.some({ videoId, progress: 0 })
        yield* runSeparation(videoId, model, song)
        yield* cache
          .keep(videoId, Date.now())
          .pipe(Effect.mapError(failure(videoId, 'Failed')))
        yield* Effect.logInfo(
          `Separated a karaoke track in ${Math.round((Date.now() - started) / 1000)} s`,
          videoId,
        )
        yield* cache.evict(false)
      }).pipe(
        Effect.tapError(error =>
          Effect.logWarning(
            'Separating a karaoke track failed',
            videoId,
            error.message,
          ).pipe(
            Effect.andThen(
              Effect.sync(() => failures.remember(videoId, error)),
            ),
          ),
        ),
        Effect.ensuring(
          cache.dropPart(videoId).pipe(
            Effect.andThen(
              Effect.sync(() => {
                maybeWorking = Option.none()
              }),
            ),
          ),
        ),
        Effect.ignore,
        Effect.withSpan('Karaoke.separate', { attributes: { videoId } }),
      )

    /** The first song on a fresh list that has no track and didn't just fail. */
    const nextSong = Effect.gen(function* () {
      if (!planIsFresh()) return Option.none<string>()
      for (const videoId of plan) {
        if (Option.isSome(failures.recent(videoId))) continue
        if (yield* cache.isReady(videoId)) continue
        return Option.some(videoId)
      }
      return Option.none<string>()
    })

    const work = Effect.gen(function* () {
      const maybeSong = yield* nextSong
      if (Option.isNone(maybeSong)) {
        yield* Queue.take(wake)
        return
      }
      const maybeModel = yield* checkedModel
      if (Option.isNone(maybeModel)) {
        yield* Queue.take(wake)
        return
      }
      yield* separate(maybeSong.value, maybeModel.value)
    })
    yield* Effect.forkIn(Effect.forever(work), scope)
    // Look at the model now, so the TV learns early whether there is karaoke.
    yield* Effect.forkIn(checkedModel, scope)

    const statusFor = (videoId: string) =>
      Effect.gen(function* () {
        const isReady = yield* cache.isReady(videoId)
        if (isReady) yield* cache.touch(videoId)
        return statusOf({
          videoId,
          isReady,
          maybeWorking,
          maybeFailure: failures.recent(videoId),
          maybeNoModel: noModel(),
        })
      })

    const prepare = (videoIds: ReadonlyArray<string>) =>
      Effect.gen(function* () {
        plan = planOf(videoIds)
        planAt = Date.now()
        yield* Queue.offer(wake, undefined)
        return yield* Effect.forEach(plan, statusFor)
      })

    const file = (videoId: string, part: KaraokePart) =>
      Effect.gen(function* () {
        if (!VIDEO_ID.test(videoId) || !(yield* cache.isReady(videoId))) {
          return Option.none<{ path: string; size: number }>()
        }
        const filePath = cache.file(videoId, part)
        return yield* fs.stat(filePath).pipe(
          Effect.map(info =>
            Option.some({ path: filePath, size: Number(info.size) }),
          ),
          Effect.orElseSucceed(() =>
            Option.none<{ path: string; size: number }>(),
          ),
        )
      })

    const pitchTrack = (videoId: string) =>
      Effect.gen(function* () {
        if (!VIDEO_ID.test(videoId) || !(yield* cache.isReady(videoId))) {
          return Option.none<PitchTrack>()
        }
        return yield* fs.readFileString(cache.pitchFile(videoId)).pipe(
          Effect.map(text => Option.fromNullishOr(pitchTrackOf(text))),
          Effect.orElseSucceed(() => Option.none<PitchTrack>()),
        )
      })

    return Karaoke.of({ prepare, file, pitchTrack })
  }),
)
