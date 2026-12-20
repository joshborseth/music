import { createHash } from 'node:crypto'

import type { LyricLine } from '@music/shared'

import type { VisualPlan } from './plans.ts'

/*
 * What a song's film is told beyond the song's own analysis: the lyrics to
 * draw into it, and the plan an agent made for it (`plans.ts`)
 * (`music-film --script`, read by `apps/tv/src/visuals/offline/script.rs`). A film is kept by its
 * script's key, so a song whose script changes gets another film.
 */

export interface FilmScript {
  /** Eight hex digits that change with the script. */
  readonly key: string
  /** The file `music-film` reads. */
  readonly json: string
  /**
   * Whether it says what becomes of the song's lyrics, so the TV shows no
   * subtitles over the film: it draws them, or a plan wants none.
   */
  readonly hasLyrics: boolean
}

/** A song's film with its lyrics, and without them. */
export interface FilmScripts {
  readonly withLyrics: FilmScript
  readonly bare: FilmScript
  /**
   * The words of its lyrics can still be timed (`words/service.ts`): until
   * then they are drawn a phrase at a time.
   */
  readonly isDraft: boolean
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

/** The song's lines and its plan, as `music-film` reads them. */
const scriptWith = (
  lines: ReadonlyArray<LyricLine>,
  plan: VisualPlan,
  hasLyrics: boolean,
): FilmScript => {
  const json = JSON.stringify({
    lines: lines.map(({ startSeconds, text, words }) => ({
      startSeconds,
      text,
      words: words.map(word => ({
        startSeconds: word.startSeconds,
        text: word.text,
      })),
    })),
    // What the words do changes nothing without any, so a song without them
    // keeps its film. NOTE: `undefined` is left out.
    ...(lines.length > 0 && {
      show: plan.lyrics,
      shownLines: plan.lyrics === 'lines' ? plan.lyricLines : undefined,
      style: plan.lyricStyle,
      keyWords: plan.keyWords,
    }),
    intensity: plan.intensity,
    scenes: plan.scenes,
  })
  return {
    key: createHash('sha256').update(json).digest('hex').slice(0, 8),
    json,
    hasLyrics,
  }
}

/** The film of a song with no lyrics to draw, and no plan. */
export const bareScript: FilmScript = scriptWith([], {}, false)

/** A song's two scripts; the same one when its lyrics can't be drawn. */
export const filmScripts = (
  lines: ReadonlyArray<LyricLine>,
  plan: VisualPlan = {},
  canTimeWords = false,
): FilmScripts => {
  const bare = scriptWith([], plan, false)
  if (plan.lyrics === 'none' && lines.length > 0) {
    return { withLyrics: { ...bare, hasLyrics: true }, bare, isDraft: false }
  }
  return canDrawLyrics(lines)
    ? { withLyrics: scriptWith(lines, plan, true), bare, isDraft: canTimeWords }
    : { withLyrics: bare, bare, isDraft: false }
}
