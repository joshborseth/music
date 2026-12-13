/*
 * The lab's Orrery rig agrees with the TV's: both check themselves
 * against the same fixture (`orrery.rs` writes it with
 * `ORRERY_FIXTURE=write cargo test -p music-tv orrery`).
 *
 *   bun test apps/tv/visuals-lab/orrery.test.ts
 */

import { expect, test } from 'bun:test'

import fixture from '../src/visuals/fixtures/orrery-rig.json'
import { type OrreryInput, orreryRig } from './orrery.ts'

test('the lab works out the same rig as the TV', () => {
  // The fixture's arrays are plain JSON lists of numbers.
  type Row = ReadonlyArray<number>
  const cases: ReadonlyArray<{
    readonly input: OrreryInput
    readonly rig: Readonly<
      Record<
        'eye' | 'right' | 'up' | 'forward' | 'moment' | 'more' | 'build',
        Row
      >
    > & { readonly orbits: ReadonlyArray<Row> }
  }> = fixture
  for (const { input, rig } of cases) {
    const got = orreryRig(input)
    const pairs: Array<[Row, Row]> = [
      [rig.eye, got.eye],
      [rig.right, got.right],
      [rig.up, got.up],
      [rig.forward, got.forward],
      [rig.moment, got.moment],
      [rig.more, got.more],
      [rig.build, got.build],
      ...rig.orbits.map((orbit, i): [Row, Row] => [orbit, got.orbits[i] ?? []]),
    ]
    for (const [want, have] of pairs)
      want.forEach((value, i) => expect(have[i] ?? NaN).toBeCloseTo(value, 3))
  }
})
