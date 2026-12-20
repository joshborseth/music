import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { Effect, Option, Schema } from 'effect'

import filmScript from '../../../../fixtures/film/script.json'
import { SCENES, VisualPlan, makeVisualPlans } from './plans.ts'
import { bareScript, filmScripts } from './script.ts'

const LINES = filmScript.lines

describe('visual plans', () => {
  test('a song’s own plan goes over the one for every song', () => {
    const db = new Database(':memory:', { strict: true })
    const plans = makeVisualPlans(db)
    const planFor = (videoId: string) => Effect.runSync(plans.planFor(videoId))
    expect(planFor('song')).toEqual({})
    Effect.runSync(plans.keep(null, { intensity: 0.4, lyrics: 'hook' }))
    Effect.runSync(plans.keep('song', { intensity: 0.9, lyricStyle: 'slam' }))
    expect(planFor('song')).toEqual({
      intensity: 0.9,
      lyrics: 'hook',
      lyricStyle: 'slam',
    })
    expect(planFor('other')).toEqual({ intensity: 0.4, lyrics: 'hook' })
    // Opening the same file again keeps them; an empty plan takes one away.
    const again = makeVisualPlans(db)
    Effect.runSync(again.keep('song', {}))
    expect(Effect.runSync(again.kept('song'))).toEqual(Option.none())
    expect(planFor('song')).toEqual({ intensity: 0.4, lyrics: 'hook' })
  })
})

describe('a planned film’s script', () => {
  test('is what the renderer reads, with every scene there is', () => {
    const plan = Schema.decodeUnknownSync(VisualPlan)({
      intensity: filmScript.intensity,
      lyrics: filmScript.show,
      lyricLines: filmScript.shownLines,
      lyricStyle: filmScript.style,
      keyWords: filmScript.keyWords,
      scenes: filmScript.scenes,
    })
    const { withLyrics } = filmScripts(LINES, plan)
    expect(JSON.parse(withLyrics.json)).toEqual(filmScript)
    expect(filmScript.scenes.map(({ scene }) => scene)).toEqual(
      SCENES.map(({ name }) => name),
    )
  })

  test('without a plan, a song keeps the film it had', () => {
    const { withLyrics, bare } = filmScripts(LINES)
    expect(JSON.parse(withLyrics.json)).toEqual({ lines: LINES })
    expect(bare).toEqual(bareScript)
  })

  test('with no lyrics wanted, the film has none, and nor do subtitles', () => {
    const { withLyrics, bare } = filmScripts(LINES, { lyrics: 'none' })
    expect(withLyrics.hasLyrics).toBe(true)
    expect(withLyrics.key).toBe(bare.key)
    expect(bare.hasLyrics).toBe(false)
    // How words would look says nothing to a film without any.
    expect(filmScripts([], { lyricStyle: 'slam' }).withLyrics).toEqual(
      bareScript,
    )
  })
})
