import { Database } from 'bun:sqlite'
import {
  Config,
  Context,
  Effect,
  FileSystem,
  Layer,
  Option,
  Path,
  Schema,
} from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'

import { Tv } from '@music/shared'

import { tryCache } from '../background.ts'
import { singerName } from './mic.ts'

/*
 * Karaoke scores: every song each singer sang to the end, in SQLite
 * (`KARAOKE_DB_PATH`), so the TV can say when someone beat their best.
 * Singers are told apart only by the name their phone gave.
 */

const MIGRATIONS: ReadonlyArray<string> = [
  `
  CREATE TABLE karaoke_scores (
    video_id TEXT NOT NULL,
    singer TEXT NOT NULL,
    score INTEGER NOT NULL,
    sung_at INTEGER NOT NULL
  ) STRICT;
  CREATE INDEX karaoke_scores_by_song ON karaoke_scores (video_id, singer);
  `,
]

const BestRow = Schema.Struct({ best: Schema.NullOr(Schema.Number) })
const decodeBestRow = Schema.decodeUnknownOption(BestRow)
const VersionRow = Schema.Struct({ user_version: Schema.Number })
const decodeVersionRow = Schema.decodeUnknownOption(VersionRow)

export interface ScoreBook {
  /** Keep a score; answers the singer's best for the song with it, and before it. */
  readonly record: (score: Tv.TvKaraokeScore, now: number) => Tv.TvKaraokeBest
}

export const makeScoreBook = (db: Database): ScoreBook => {
  db.run('PRAGMA journal_mode = WAL')
  const schemaVersion = Option.match(
    decodeVersionRow(db.query('PRAGMA user_version').get()),
    { onNone: () => 0, onSome: row => row.user_version },
  )
  db.transaction(() => {
    for (const step of MIGRATIONS.slice(schemaVersion)) db.run(step)
    db.run(`PRAGMA user_version = ${MIGRATIONS.length}`)
  })()
  const best = db.query(
    'SELECT MAX(score) AS best FROM karaoke_scores WHERE video_id = ? AND singer = ?',
  )
  const insert = db.query(
    'INSERT INTO karaoke_scores (video_id, singer, score, sung_at) VALUES (?, ?, ?, ?)',
  )
  return {
    record: (entry, now) => {
      const singer = singerName(entry.singer)
      const score = Math.round(Math.min(10_000, Math.max(0, entry.score)))
      return db.transaction(() => {
        const previousBest = Option.match(
          decodeBestRow(best.get(entry.videoId, singer)),
          { onNone: () => null, onSome: row => row.best },
        )
        insert.run(entry.videoId, singer, score, now)
        return { best: Math.max(score, previousBest ?? 0), previousBest }
      })()
    },
  }
}

export class KaraokeScores extends Context.Service<
  KaraokeScores,
  {
    readonly record: (
      score: Tv.TvKaraokeScore,
    ) => Effect.Effect<Tv.TvKaraokeBest>
  }
>()('music/KaraokeScores') {}

export const KaraokeScoresLive = Layer.effect(KaraokeScores)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const file = yield* Config.String('KARAOKE_DB_PATH').pipe(
      Config.withDefault(
        path.join(home, '.local', 'share', 'music', 'karaoke.sqlite'),
      ),
    )
    yield* fs
      .makeDirectory(path.dirname(file), { recursive: true })
      .pipe(Effect.orDie)
    const db = yield* Effect.acquireRelease(
      Effect.sync(() => new Database(file, { create: true, strict: true })),
      database => Effect.sync(() => database.close()),
    )
    const book = makeScoreBook(db)
    return KaraokeScores.of({
      record: score =>
        tryCache(
          'Keeping a karaoke score failed',
          score.videoId,
          () => book.record(score, Date.now()),
          () => ({
            best: score.score,
            previousBest: null,
          }),
        ),
    })
  }),
)

const encodeBest = HttpServerResponse.schemaJson(Tv.TvKaraokeBest)

/** `POST /tv/karaoke/score`: keep a singer's score, and answer their best. */
export const ScoreRoute = HttpRouter.use(router =>
  Effect.gen(function* () {
    const scores = yield* KaraokeScores
    yield* router.add(
      'POST',
      '/tv/karaoke/score',
      Effect.gen(function* () {
        const body = yield* HttpServerRequest.schemaBodyJson(
          Tv.TvKaraokeScore,
        ).pipe(Effect.option)
        if (Option.isNone(body)) {
          return HttpServerResponse.text('The body must be a TvKaraokeScore', {
            status: 400,
          })
        }
        const best = yield* scores.record(body.value)
        return yield* encodeBest(best).pipe(
          Effect.orElseSucceed(() =>
            HttpServerResponse.text('Could not encode', { status: 500 }),
          ),
        )
      }),
    )
  }),
)
