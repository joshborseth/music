import { describe, expect, test } from 'bun:test'
import { Effect, Fiber, Option } from 'effect'
import { TestClock } from 'effect/testing'

import {
  HomeAssistantError,
  WakeError,
  keepWaking,
  makeTvWaker,
  powerService,
} from './wake.ts'

const TV = { id: 'tv', name: 'TV' }

/** A Home Assistant whose TV says `states` in turn, and stays at the last. */
const setUp = (
  states: ReadonlyArray<string>,
  maybePowerEntityId: Option.Option<string> = Option.none(),
) => {
  const calls: Array<string> = []
  let look = 0
  const waker = makeTvWaker(
    {
      stateOf: () =>
        Effect.sync(() => states[Math.min(look++, states.length - 1)] ?? ''),
      callService: (service, data) =>
        Effect.sync(() => {
          calls.push(
            [service, data['entity_id'], data['activity']]
              .filter(part => part !== undefined)
              .join(' '),
          )
        }),
    },
    {
      device: TV,
      entityId: 'remote.tv',
      launchUrl: 'music://play',
      maybePowerEntityId,
    },
  )
  return { waker, calls, looks: () => look }
}

/** Starts `effect` on a test clock, lets `seconds` pass, and stops it. */
const runFor = <A, E>(effect: Effect.Effect<A, E>, seconds: number) =>
  Effect.runPromise(
    Effect.gen(function* () {
      const fiber = yield* Effect.forkChild(effect)
      yield* TestClock.adjust(`${seconds} seconds`)
      const isDone = fiber.pollUnsafe() !== undefined
      yield* Fiber.interrupt(fiber)
      return isDone
    }).pipe(Effect.provide(TestClock.layer())),
  )

const POWER = 'remote/turn_on remote.tv'
const OPEN = 'remote/turn_on remote.tv music://play'

describe('makeTvWaker', () => {
  test('opens the app at once on a TV that is on', async () => {
    const { waker, calls } = setUp(['on'])
    await Effect.runPromise(waker.wake('tv'))
    expect(calls).toEqual([OPEN])
  })

  test('turns on a TV that is off, and opens the app over its home screen', async () => {
    const early = setUp(['off', 'off', 'on'])
    expect(await runFor(early.waker.wake('tv'), 4)).toBe(false)
    expect(early.calls).toEqual([POWER])
    const settled = setUp(['off', 'off', 'on'])
    expect(await runFor(settled.waker.wake('tv'), 5)).toBe(true)
    expect(settled.calls).toEqual([POWER, OPEN])
  })

  test('presses power once on a TV that does not come on, since it toggles', async () => {
    const { waker, calls } = setUp(['off'])
    expect(await runFor(waker.wake('tv'), 15)).toBe(true)
    expect(calls).toEqual([POWER])
  })

  test('says a TV off the network is unreachable, and asks nothing of it', async () => {
    const { waker, calls } = setUp(['unavailable'])
    const error = await Effect.runPromise(Effect.flip(waker.wake('tv')))
    expect(error.isUnreachable).toBe(true)
    expect(calls).toEqual([])
  })

  test('presses the power entity, waits for the TV, then opens the app', async () => {
    const { waker, calls } = setUp(
      ['unavailable', 'unavailable', 'off', 'off', 'on'],
      Option.some('script.tv_power'),
    )
    expect(await runFor(waker.wake('tv'), 10)).toBe(true)
    expect(calls).toEqual(['homeassistant/turn_on script.tv_power', OPEN])
  })

  test('does not press the remote’s power while the TV starts up', async () => {
    const { waker, calls } = setUp(
      ['unavailable', 'off'],
      Option.some('button.tv_power'),
    )
    await runFor(waker.wake('tv'), 4)
    expect(calls).toEqual(['button/press button.tv_power'])
  })

  test('a failed call to Home Assistant is not an unreachable TV', async () => {
    const waker = makeTvWaker(
      {
        stateOf: () =>
          Effect.fail(new HomeAssistantError({ message: 'answered 500' })),
        callService: () => Effect.void,
      },
      {
        device: TV,
        entityId: 'remote.tv',
        launchUrl: 'music://play',
        maybePowerEntityId: Option.none(),
      },
    )
    const error = await Effect.runPromise(Effect.flip(waker.wake('tv')))
    expect(error.isUnreachable).toBe(false)
    expect(error.message).toBe('answered 500')
    expect(await Effect.runPromise(waker.isPoweredOn('tv'))).toEqual(
      Option.none(),
    )
  })
})

test('powerService presses buttons and turns on the rest', () => {
  expect(powerService('button.tv_power')).toBe('button/press')
  expect(powerService('input_button.tv')).toBe('input_button/press')
  expect(powerService('script.tv_power')).toBe('homeassistant/turn_on')
})

describe('keepWaking', () => {
  const unreachable = new WakeError({
    deviceId: 'tv',
    message: 'asleep',
    isUnreachable: true,
  })

  test('says nothing of a TV that drops off the network for a moment', async () => {
    let isBack = false
    let told = 0
    let woken = 0
    await Effect.runPromise(
      Effect.gen(function* () {
        const fiber = yield* Effect.forkChild(
          keepWaking({
            wake: Effect.suspend(() => {
              if (!isBack) return Effect.fail(unreachable)
              woken += 1
              return Effect.void
            }),
            isReachable: Effect.sync(() => isBack),
            onUnreachable: Effect.sync(() => {
              told += 1
            }),
          }),
        )
        yield* TestClock.adjust('20 seconds')
        isBack = true
        yield* TestClock.adjust('5 seconds')
        expect([told, woken]).toEqual([0, 1])
        yield* Fiber.interrupt(fiber)
      }).pipe(Effect.provide(TestClock.layer())),
    )
  })

  test('tells once, and wakes the TV as soon as it is back', async () => {
    let isBack = false
    let told = 0
    let woken = 0
    await Effect.runPromise(
      Effect.gen(function* () {
        const fiber = yield* Effect.forkChild(
          keepWaking({
            wake: Effect.suspend(() => {
              if (!isBack) return Effect.fail(unreachable)
              woken += 1
              return Effect.void
            }),
            isReachable: Effect.sync(() => isBack),
            onUnreachable: Effect.sync(() => {
              told += 1
            }),
          }),
        )
        yield* TestClock.adjust('30 seconds')
        expect([told, woken]).toEqual([1, 0])
        isBack = true
        yield* TestClock.adjust('5 seconds')
        expect([told, woken]).toEqual([1, 1])
        // The app still has not connected: the TV is asked again.
        yield* TestClock.adjust('20 seconds')
        expect([told, woken]).toEqual([1, 2])
        yield* Fiber.interrupt(fiber)
      }).pipe(Effect.provide(TestClock.layer())),
    )
  })

  test('gives up when Home Assistant fails', async () => {
    const error = await Effect.runPromise(
      Effect.flip(
        keepWaking({
          wake: Effect.fail(
            new WakeError({
              deviceId: 'tv',
              message: 'down',
              isUnreachable: false,
            }),
          ),
          isReachable: Effect.succeed(true),
          onUnreachable: Effect.void,
        }),
      ),
    )
    expect(error.message).toBe('down')
  })
})
