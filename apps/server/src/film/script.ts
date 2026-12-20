import { createHash } from 'node:crypto'

import type { LyricLine } from '@music/shared'

/*
 * What a song's film is told beyond the song's own analysis: the lyrics to
 * draw into it, and how (`music-film --script`, read by
 * `apps/tv/src/visuals/offline/words/mod.rs`). A film is kept by its
 * script's key, so a song whose script changes gets another film.
 */

export interface FilmScript {
  /** Eight hex digits that change with the script. */
  readonly key: string
  /** The file `music-film` reads. */
  readonly json: string
  /** Whether it has lyrics to draw. */
  readonly hasLyrics: boolean
}

/** A song's film with its lyrics, and without them. */
export interface FilmScripts {
  readonly withLyrics: FilmScript
  readonly bare: FilmScript
}

/**
 * The letters the film's font has (Inter): Latin, Greek, and Cyrillic. A
 * song with others in it is drawn without words, and the TV shows its own
 * subtitles, whose fonts have every script.
 */
const DRAWABLE =
  /^[\p{Script=Latin}\p{Script=Greek}\p{Script=Cyrillic}\p{Script=Common}\p{Script=Inherited}]*$/u

export const canDrawLyrics = (lines: ReadonlyArray<LyricLine>): boolean =>
  lines.some(line => /[\p{L}\p{N}]/u.test(line.text)) &&
  lines.every(line => DRAWABLE.test(line.text))

const scriptWith = (lines: ReadonlyArray<LyricLine>): FilmScript => {
  const json = JSON.stringify({
    lines: lines.map(({ startSeconds, text, words }) => ({
      startSeconds,
      text,
      words: words.map(word => ({
        startSeconds: word.startSeconds,
        text: word.text,
      })),
    })),
  })
  return {
    key: createHash('sha256').update(json).digest('hex').slice(0, 8),
    json,
    hasLyrics: lines.length > 0,
  }
}

/** The film of a song with no lyrics to draw. */
export const bareScript: FilmScript = scriptWith([])

/** A song's two scripts; the same one when its lyrics can't be drawn. */
export const filmScripts = (lines: ReadonlyArray<LyricLine>): FilmScripts => ({
  withLyrics: canDrawLyrics(lines) ? scriptWith(lines) : bareScript,
  bare: bareScript,
})
