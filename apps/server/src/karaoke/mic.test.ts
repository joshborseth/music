import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { Schema } from 'effect'

import { Karaoke } from '@music/shared'

import { saneSamples, singerName } from './mic.ts'
import { makeScoreBook } from './scores.ts'

const FIXTURES = new URL('../../../../fixtures/karaoke/', import.meta.url)
const read = async (name: string): Promise<unknown> =>
  JSON.parse(await Bun.file(new URL(name, FIXTURES)).text())

describe('the mic', () => {
  test.each([
    ['mic-hello.json', Karaoke.MicMessage],
    ['mic-pitch.json', Karaoke.MicMessage],
    ['mic-status.json', Karaoke.MicStatus],
    ['tv-singer.json', Karaoke.TvMicMessage],
    ['tv-singer-none.json', Karaoke.TvMicMessage],
    ['tv-pitch.json', Karaoke.TvMicMessage],
  ] as const)('%s decodes', async (name, schema) => {
    expect(Schema.decodeUnknownExit(schema)(await read(name))._tag).toBe(
      'Success',
    )
  })

  test('every fixture is covered', async () => {
    const names = await Array.fromAsync(
      new Bun.Glob('*.json').scan({ cwd: FIXTURES.pathname }),
    )
    expect(names.length).toBe(6)
  })

  test('singerName trims, squeezes, shortens, and fills in', () => {
    expect(singerName('  Josh   B ')).toBe('Josh B')
    expect(singerName('')).toBe('Singer')
    expect(singerName('x'.repeat(50))).toHaveLength(30)
  })

  test('saneSamples drops readings that cannot be', () => {
    expect(
      saneSamples([
        [30, 60.5, 0.4],
        [-1, 60, 0.4],
        [30, 200, 0.4],
        [30, null, Number.NaN],
        [20_000, 60, 0.4],
        [0, null, 0],
      ]),
    ).toEqual([
      [30, 60.5, 0.4],
      [0, null, 0],
    ])
    const many = Array.from({ length: 150 }, (_, i): Karaoke.MicSample => [
      i,
      60,
      0.5,
    ])
    expect(saneSamples(many)).toHaveLength(100)
  })
})

describe('the score book', () => {
  test('keeps each score and answers the best before it', () => {
    const book = makeScoreBook(new Database(':memory:'))
    const sing = (singer: string, score: number) =>
      book.record({ videoId: 'abcdefghijk', singer, score }, 1)
    expect(sing('Josh', 5000)).toEqual({ best: 5000, previousBest: null })
    expect(sing('Josh', 4000)).toEqual({ best: 5000, previousBest: 5000 })
    expect(sing(' Josh ', 7000.4)).toEqual({ best: 7000, previousBest: 5000 })
    expect(sing('Sam', 12_000)).toEqual({ best: 10_000, previousBest: null })
  })
})
