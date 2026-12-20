import { Database } from 'bun:sqlite'
import {
  Config,
  Context,
  Duration,
  Effect,
  FileSystem,
  Layer,
  Option,
  Path,
  Schema,
  Semaphore,
  Stream,
} from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'
import { fileURLToPath } from 'node:url'

import type { LyricLine } from '@music/shared'

import { AudioStore } from '../audioStore.ts'
import { makeFailureMemory, tryCache } from '../background.ts'
import { ensureModel } from '../modelFile.ts'
import { SURE, SURE_SHARE, spelled } from './align.ts'
import {
  type TimedWords,
  TimedWordsJson,
  type WordTimesCache,
  makeWordTimesCache,
} from './cache.ts'
import { SPEECH_MODEL, VOCALS_MODEL } from './models.ts'

/*
 * When each word of a song is sung, for the lyrics drawn into its film.
 * Timed lyrics only say when a line starts. A guess at the words inside it
 * is out of time often enough to see, so a word comes in as it is sung only
 * where this heard it: the voice is taken out of the music, and the words
 * are found in it (`vocals.ts`, `speech.ts`, `align.ts`).
 *
 * It takes about half the song's length on most of this machine's threads,
 * and three gigabytes, so it runs in a process of its own (`runner.ts`) at
 * the lowest priority, one song at a time, ahead of the song's turn
 * (`film/service.ts` asks), and its answer is kept (`cache.ts`).
 */

/** A song that failed is not tried again for this long. */
const FAILURE_RETRY_MS = 6 * 60 * 60 * 1000
/** Without room or a model, it is tried again after this long. */
const NOT_NOW_RETRY_MS = 15 * 60 * 1000
const FAILURES_KEPT = 500
const RUN_TIMEOUT = Duration.minutes(30)
/** Memory the machine must have free before a run. */
const ROOM_BYTES = 5 * 1024 * 1024 * 1024
/** A longer "song" is a mix or an album. */
const LONGEST_SECONDS = 15 * 60

export class WordTimesError extends Schema.TaggedError<WordTimesError>()(
  'WordTimesError',
  {
    videoId: Schema.String,
    /** `NotNow`: no room, or no models; `Failed`: the song or a model broke. */
    reason: Schema.Literals(['NotNow', 'Failed']),
    message: Schema.String,
  },
) {}

type Lines = ReadonlyArray<LyricLine>

export class WordTimes extends Context.Service<
  WordTimes,
  {
    /**
     * The song's lines with the word times found for them. None when they
     * can still be worked out (`listen`): the lines have no word times yet.
     */
    readonly known: (
      videoId: string,
      lines: Lines,
    ) => Effect.Effect<Option.Option<Lines>>
    /** Works the song's word times out, unless they are known. */
    readonly listen: (videoId: string, lines: Lines) => Effect.Effect<void>
  }
>()('music/WordTimes') {}

/** No word times, and none on their way. */
export const wordTimesOff = WordTimes.of({
  known: (_videoId, lines) => Effect.succeed(Option.some(lines)),
  listen: () => Effect.void,
})

const isSure = (line: TimedWords[number]) => line !== null && line.score >= SURE

/** The lines, each with its words if they are sure enough. */
export const withWords = (lines: Lines, timed: TimedWords): Lines => {
  const found = timed.filter(line => line !== null).length
  if (timed.filter(isSure).length < found * SURE_SHARE) return lines
  return lines.map((line, index) => {
    const words = timed[index]
    return words === undefined || words === null || !isSure(words)
      ? line
      : { ...line, words: words.words }
  })
}

/** Whether there is anything to listen for: lines with no word times. */
const canBeTimed = (lines: Lines): boolean =>
  lines.every(line => line.words.length === 0) &&
  (lines.at(-1)?.startSeconds ?? Infinity) < LONGEST_SECONDS &&
  lines.some(line => (spelled(line.text)?.length ?? 0) > 0)

export type ListenToSong = (
  videoId: string,
  lines: Lines,
) => Effect.Effect<TimedWords, WordTimesError>

/** The service on a cache and a way to time a song: one song at a time. */
export const makeWordTimes = Effect.fnUntraced(function* (
  cache: WordTimesCache,
  listenToSong: ListenToSong,
  now: () => number,
) {
  const listening = yield* Semaphore.make(1)
  const failures = makeFailureMemory<WordTimesError>({
    retryMs: error =>
      error.reason === 'NotNow' ? NOT_NOW_RETRY_MS : FAILURE_RETRY_MS,
    now,
    capacity: FAILURES_KEPT,
  })

  const known = (videoId: string, lines: Lines) =>
    Effect.gen(function* () {
      if (!canBeTimed(lines)) return Option.some(lines)
      const timed = yield* tryCache(
        'Reading word times failed',
        videoId,
        () => cache.get(videoId, lines),
        () => Option.none<TimedWords>(),
      )
      if (Option.isSome(timed)) {
        return Option.some(withWords(lines, timed.value))
      }
      return Option.isSome(failures.recent(videoId))
        ? Option.some(lines)
        : Option.none<Lines>()
    })

  const listen = (videoId: string, lines: Lines) =>
    Effect.gen(function* () {
      if (Option.isSome(yield* known(videoId, lines))) return
      const timed = yield* listenToSong(videoId, lines)
      yield* tryCache(
        'Keeping word times failed',
        videoId,
        () => cache.put(videoId, lines, timed, now()),
        () => undefined,
      )
    }).pipe(
      Effect.catchDefect(defect =>
        Effect.fail(
          new WordTimesError({
            videoId,
            reason: 'Failed',
            message: `a defect: ${String(defect)}`,
          }),
        ),
      ),
      Effect.catch(error => {
        failures.remember(videoId, error)
        return Effect.logWarning(
          'Timing a song’s words failed',
          videoId,
          error.message,
        )
      }),
      listening.withPermits(1),
      Effect.withSpan('WordTimes.listen', { attributes: { videoId } }),
    )

  return WordTimes.of({ known, listen })
})

const decodeAnswer = Schema.decodeUnknownEffect(TimedWordsJson)

export const WordTimesLive = Layer.effect(WordTimes)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const audioStore = yield* AudioStore
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const dataDir = path.join(home, '.local', 'share', 'music')
    const isOn = yield* Config.Boolean('WORD_TIMES').pipe(
      Config.withDefault(true),
    )
    if (!isOn) return wordTimesOff
    const file = yield* Config.String('WORD_TIMES_DB_PATH').pipe(
      Config.withDefault(path.join(dataDir, 'word-times.sqlite')),
    )
    const modelsDir = yield* Config.String('WORD_MODELS_DIR').pipe(
      Config.withDefault(path.join(dataDir, 'models')),
    )
    // Off, the models must already be in WORD_MODELS_DIR.
    const mayDownload = yield* Config.Boolean('WORD_MODELS_DOWNLOAD').pipe(
      Config.withDefault(true),
    )
    const threads = yield* Config.Int('WORD_THREADS').pipe(
      Config.withDefault(8),
    )
    const ffmpeg = yield* Config.String('FFMPEG_PATH').pipe(
      Config.withDefault('ffmpeg'),
    )
    yield* Effect.forEach(
      [path.dirname(file), modelsDir],
      dir => fs.makeDirectory(dir, { recursive: true }),
      { discard: true },
    ).pipe(Effect.orDie)
    const db = yield* Effect.acquireRelease(
      Effect.sync(() => new Database(file, { create: true, strict: true })),
      database => Effect.sync(() => database.close()),
    )

    /**
     * The memory programs could have, the disk's cache included (which
     * `os.freemem` leaves out); no end of it where Linux doesn't say.
     */
    const availableMemory = fs.readFileString('/proc/meminfo').pipe(
      Effect.map(text => {
        const kilobytes = /^MemAvailable:\s+(\d+) kB$/mu.exec(text)?.[1]
        return kilobytes === undefined ? Infinity : Number(kilobytes) * 1024
      }),
      Effect.orElseSucceed(() => Infinity),
    )

    /** The models' paths, checked the first time they are needed. */
    let models: ReadonlyArray<string> | undefined
    const checkedModels = Effect.gen(function* () {
      if (models !== undefined) return models
      models = yield* Effect.forEach([VOCALS_MODEL, SPEECH_MODEL], model =>
        ensureModel(path.join(modelsDir, model.fileName), mayDownload, model),
      )
      return models
    })

    const run = (
      song: string,
      modelPaths: ReadonlyArray<string>,
      lines: Lines,
    ) =>
      Effect.gen(function* () {
        const runner = fileURLToPath(new URL('./runner.ts', import.meta.url))
        const asked = JSON.stringify(
          lines.map(({ startSeconds, text }) => ({ startSeconds, text })),
        )
        const handle = yield* spawner.spawn(
          ChildProcess.make(
            'nice',
            [
              ...['-n', '19', process.execPath, runner],
              ...modelPaths,
              ...[ffmpeg, song, `${threads}`],
            ],
            {
              stdin: Stream.make(new TextEncoder().encode(asked)),
              forceKillAfter: Duration.seconds(2),
            },
          ),
        )
        const [answer, log, code] = yield* Effect.all(
          [
            Stream.mkString(Stream.decodeText(handle.stdout)),
            Stream.mkString(Stream.decodeText(handle.stderr)),
            handle.exitCode,
          ],
          { concurrency: 'unbounded' },
        )
        if (code !== 0) {
          return yield* Effect.fail(
            new Error(`the runner exited ${code}: ${log.trim().slice(-300)}`),
          )
        }
        return yield* decodeAnswer(answer)
      }).pipe(Effect.scoped, Effect.timeout(RUN_TIMEOUT))

    const listenToSong: ListenToSong = (videoId, lines) =>
      Effect.gen(function* () {
        const fail =
          (reason: WordTimesError['reason']) =>
          (error: { readonly message: string }) =>
            new WordTimesError({ videoId, reason, message: error.message })
        if ((yield* availableMemory) < ROOM_BYTES) {
          return yield* fail('NotNow')({ message: 'too little memory is free' })
        }
        const modelPaths = yield* checkedModels.pipe(
          Effect.mapError(fail('NotNow')),
        )
        const started = Date.now()
        yield* audioStore.ensure(videoId).pipe(Effect.mapError(fail('Failed')))
        const source = yield* audioStore
          .open(videoId)
          .pipe(Effect.mapError(fail('Failed')))
        if (source._tag !== 'Stored') {
          return yield* fail('Failed')({ message: 'the song is not on disk' })
        }
        const timed = yield* run(source.path, modelPaths, lines).pipe(
          Effect.mapError(fail('Failed')),
        )
        const sung = lines.filter(line => line.text !== '').length
        const sure = timed.filter(isSure)
        yield* Effect.logInfo(
          `Timed a song's words in ${Math.round((Date.now() - started) / 1000)} s`,
          videoId,
          `${sure.length} of ${sung} lines sure`,
        )
        return timed
      })

    return yield* makeWordTimes(makeWordTimesCache(db), listenToSong, () =>
      Date.now(),
    )
  }),
)
