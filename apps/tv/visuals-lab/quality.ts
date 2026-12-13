/*
 * The lab's quality tier, as the TV's `gpu::Quality`: live (the TV) or a
 * film rendered ahead on a desktop GPU. `?film=1` on any page, or set
 * `quality.film` before making an engine (review.ts may): every shader then
 * gets `#define FILM 1`, scenes are drawn at the screen's full size, and
 * layers draw their `filmVertices`.
 */

export const quality: { film: boolean } = {
  film:
    typeof location !== 'undefined' &&
    new URLSearchParams(location.search).get('film') === '1',
}

/** `source` (a whole shader, starting `#version 300 es`) for the tier. */
export const withQuality = (source: string): string =>
  quality.film && source.startsWith('#version 300 es\n')
    ? source.replace('#version 300 es\n', '#version 300 es\n#define FILM 1\n')
    : source
