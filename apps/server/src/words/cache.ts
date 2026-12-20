import type { Database } from 'bun:sqlite'
import { Array, Option, Schema } from 'effect'
import { createHash } from 'node:crypto'

import { LyricWord } from '@music/shared'

import { commitWithoutWaiting } from '../sqlite.ts'
import type { SungLine } from './align.ts'

/*
 * Each song's word times, kept in a SQLite file. They took minutes to work
 * out, so every line's are kept with their score, the unsure ones too: how
 * sure is sure enough can then change without listening again.
 */

/** Bumped when the times come out differently: they are worked out again. */
export const WORDS_VERSION = 1

/** Each line's words and how sure they are; null where none were looked for. */
export const TimedWords = Schema.Array(
  Schema.NullOr(
    Schema.Struct({
      words: Schema.Array(LyricWord),
      score: Schema.Number,
    }),
  ),
)
export type TimedWords = typeof TimedWords.Type

export const TimedWordsJson = Schema.fromJsonString(
  Schema.toCodecJson(TimedWords),
)
const encodeTimed = Schema.encodeSync(TimedWordsJson)
const decodeTimed = Schema.decodeUnknownOption(TimedWordsJson)

const MIGRATIONS: ReadonlyArray<string> = [
  `
  CREATE TABLE word_times (
    video_id TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    lines_key TEXT NOT NULL,
    timed TEXT NOT NULL,
    made_at INTEGER NOT NULL
  ) STRICT;
  `,
]

const Row = Schema.Struct({ timed: Schema.String })
const decodeRow = Schema.decodeUnknownOption(Row)
const VersionRow = Schema.Struct({ user_version: Schema.Number })
const decodeVersionRow = Schema.decodeUnknownOption(VersionRow)

/** Changes with the lyrics, so that other lyrics are timed anew. */
export const linesKey = (lines: ReadonlyArray<SungLine>): string =>
  createHash('sha256')
    .update(JSON.stringify(lines.map(line => [line.startSeconds, line.text])))
    .digest('hex')
    .slice(0, 16)

export interface WordTimesCache {
  readonly get: (
    videoId: string,
    lines: ReadonlyArray<SungLine>,
  ) => Option.Option<TimedWords>
  readonly put: (
    videoId: string,
    lines: ReadonlyArray<SungLine>,
    timed: TimedWords,
    now: number,
  ) => void
}

export const makeWordTimesCache = (
  db: Database,
  version: number = WORDS_VERSION,
): WordTimesCache => {
  commitWithoutWaiting(db, 'Cache')
  const schemaVersion = Option.match(
    decodeVersionRow(db.query('PRAGMA user_version').get()),
    { onNone: () => 0, onSome: row => row.user_version },
  )
  db.transaction(() => {
    Array.forEach(MIGRATIONS.slice(schemaVersion), step => db.run(step))
    db.run(`PRAGMA user_version = ${MIGRATIONS.length}`)
  })()

  const select = db.query(
    'SELECT timed FROM word_times WHERE video_id = ? AND version = ? AND lines_key = ?',
  )
  const upsert = db.query(
    `INSERT INTO word_times (video_id, version, lines_key, timed, made_at)
     VALUES (?, ?, ?, ?, ?)
     ON CONFLICT (video_id) DO UPDATE SET
       version = excluded.version,
       lines_key = excluded.lines_key,
       timed = excluded.timed,
       made_at = excluded.made_at`,
  )

  return {
    get: (videoId, lines) =>
      Option.flatMap(
        decodeRow(select.get(videoId, version, linesKey(lines))),
        row => decodeTimed(row.timed),
      ),
    put: (videoId, lines, timed, now) => {
      upsert.run(videoId, version, linesKey(lines), encodeTimed(timed), now)
    },
  }
}
