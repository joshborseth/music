import {
  Config,
  Context,
  Effect,
  Layer,
  Option,
  Redacted,
  Schema,
} from 'effect'

/*
 * Wakes the TV and opens the Joshify app on it through Home Assistant, which
 * is already paired with the TV's built-in Android TV Remote service.
 * `remote.turn_on` presses the power key of a TV that is off, and with an
 * `activity` opens that deep link; the TV app registers `music://`. The two
 * are asked for apart: a TV that was just turned on opens its home screen
 * last, over whatever was opened as it woke, and the app closes itself when
 * it is covered. The power key toggles, and this TV ignores the key that
 * only wakes, so it is never pressed again until the first press had time
 * to work.
 *
 * All of it needs the TV on the network. This TV (a Skyworth SW-22NA) stays
 * on it while it sleeps only with "WOW, Wake on wireless network" on
 * (Settings > Network & Internet > Wake configs), and even then drops off
 * for up to half a minute at a time. Home Assistant skips an entity it can't
 * reach and still answers 200, so this asks for the entity's state first and
 * says when the TV is out of reach. `TV_POWER_HA_ENTITY` names something
 * that can turn it on without the network, such as a script that sends the
 * remote's power code from an infrared blaster.
 */

export class WakeError extends Schema.TaggedError<WakeError>()('WakeError', {
  deviceId: Schema.String,
  message: Schema.String,
  /** The TV is asleep and off the network, so no request reaches it. */
  isUnreachable: Schema.Boolean,
}) {}

/** The part of a Home Assistant entity's state this reads. */
const EntityState = Schema.Struct({ state: Schema.String })
const decodeEntityState = Schema.decodeUnknownEffect(EntityState)

/** A remote entity is `on` or `off`; anything else (`unavailable`) is unknown. */
export const powerFromState = (state: string): Option.Option<boolean> => {
  if (state === 'on') {
    return Option.some(true)
  } else if (state === 'off') {
    return Option.some(false)
  } else {
    return Option.none()
  }
}

export interface WakeableDevice {
  readonly id: string
  readonly name: string
}

export class TvWaker extends Context.Service<
  TvWaker,
  {
    /** Devices that can be woken, so they show up even while offline. */
    readonly devices: ReadonlyArray<WakeableDevice>
    /** Turn the device on and open the app. Fails when it is out of reach. */
    readonly wake: (deviceId: string) => Effect.Effect<void, WakeError>
    /**
     * Whether the TV itself is on, as Home Assistant sees it. `None` when
     * Home Assistant can't tell (it lost the TV, or did not answer).
     */
    readonly isPoweredOn: (
      deviceId: string,
    ) => Effect.Effect<Option.Option<boolean>>
  }
>()('music/TvWaker') {}

// HOME ASSISTANT

export class HomeAssistantError extends Schema.TaggedError<HomeAssistantError>()(
  'HomeAssistantError',
  { message: Schema.String },
) {}

/** The two things this asks of Home Assistant. */
export interface HomeAssistant {
  readonly stateOf: (
    entityId: string,
  ) => Effect.Effect<string, HomeAssistantError>
  readonly callService: (
    service: string,
    data: Readonly<Record<string, string>>,
  ) => Effect.Effect<void, HomeAssistantError>
}

const HomeAssistantConfig = Config.all({
  url: Config.String('HA_URL').pipe(
    Config.withDefault('http://127.0.0.1:8123'),
  ),
  token: Config.Redacted('HA_TOKEN'),
  entityId: Config.String('TV_HA_ENTITY'),
  maybePowerEntityId: Config.option(Config.String('TV_POWER_HA_ENTITY')),
})

const homeAssistantAt = (
  url: string,
  token: Redacted.Redacted,
): HomeAssistant => {
  const request = (path: string, init: RequestInit) =>
    Effect.tryPromise({
      try: async signal => {
        const response = await fetch(`${url}/api/${path}`, {
          ...init,
          signal,
          headers: {
            authorization: `Bearer ${Redacted.value(token)}`,
            'content-type': 'application/json',
          },
        })
        if (!response.ok) {
          throw new Error(`Home Assistant answered ${response.status}`)
        }
        const body: unknown = await response.json()
        return body
      },
      catch: cause =>
        new HomeAssistantError({
          message: cause instanceof Error ? cause.message : String(cause),
        }),
    })
  const timedOut = () =>
    new HomeAssistantError({ message: 'Home Assistant timed out' })
  return {
    stateOf: entityId =>
      request(`states/${encodeURIComponent(entityId)}`, {}).pipe(
        Effect.flatMap(decodeEntityState),
        Effect.map(({ state }) => state),
        Effect.timeout('5 seconds'),
        Effect.catchTags({
          SchemaError: error =>
            Effect.fail(new HomeAssistantError({ message: error.message })),
          TimeoutError: () => Effect.fail(timedOut()),
        }),
      ),
    callService: (service, data) =>
      request(`services/${service}`, {
        method: 'POST',
        body: JSON.stringify(data),
      }).pipe(
        Effect.asVoid,
        Effect.timeout('15 seconds'),
        Effect.catchTag('TimeoutError', () => Effect.fail(timedOut())),
      ),
  }
}

// WAKING

/** How often the TV is looked for after its power button was pressed. */
const POWER_POLL = '1 second'
/** How many looks a TV gets to join the network after that. */
const POWER_LOOKS = 40
/**
 * How many looks in a row may say the TV is off before it counts as off. A
 * TV starting up is back on the network before it says it is on, and the
 * remote's power key would turn it straight off again.
 */
const OFF_LOOKS = 8
/** How many looks a TV on the network gets to turn on; it takes about 3. */
const ON_LOOKS = 12
/**
 * How long a TV that just turned on gets to open its home screen, which it
 * does within a second, before the app is opened over it.
 */
const SETTLE = '3 seconds'

/**
 * The service that runs a Home Assistant entity once: a button is pressed,
 * and a script, scene, or switch is turned on.
 */
export const powerService = (entityId: string): string => {
  const domain = entityId.split('.')[0] ?? ''
  return domain === 'button' || domain === 'input_button'
    ? `${domain}/press`
    : 'homeassistant/turn_on'
}

export interface TvSettings {
  readonly device: WakeableDevice
  readonly entityId: string
  readonly launchUrl: string
  /** What turns the TV on without the network (`TV_POWER_HA_ENTITY`). */
  readonly maybePowerEntityId: Option.Option<string>
}

/** A waker for one TV that Home Assistant knows. */
export const makeTvWaker = (
  home: HomeAssistant,
  settings: TvSettings,
): TvWaker['Service'] => {
  const { device, entityId, launchUrl } = settings
  const power = Effect.map(home.stateOf(entityId), powerFromState)

  /** Wait for a TV whose power button was just pressed to join the network. */
  const waitForTv = Effect.gen(function* () {
    let offLooks = 0
    for (let look = 0; look < POWER_LOOKS; look++) {
      yield* Effect.sleep(POWER_POLL)
      const maybeOn = yield* power
      if (Option.contains(maybeOn, true)) return maybeOn
      offLooks = Option.isSome(maybeOn) ? offLooks + 1 : 0
      if (offLooks >= OFF_LOOKS) return maybeOn
    }
    return Option.none<boolean>()
  })

  /** Press the power entity, when there is one, for a TV out of reach. */
  const reach = Effect.gen(function* () {
    if (Option.isNone(settings.maybePowerEntityId)) {
      return Option.none<boolean>()
    }
    const powerEntityId = settings.maybePowerEntityId.value
    yield* home.callService(powerService(powerEntityId), {
      entity_id: powerEntityId,
    })
    return yield* waitForTv
  })

  /** Turn on a TV that is off but on the network; whether it came on. */
  const turnOn = Effect.gen(function* () {
    yield* home.callService('remote/turn_on', { entity_id: entityId })
    for (let look = 0; look < ON_LOOKS; look++) {
      yield* Effect.sleep(POWER_POLL)
      if (Option.contains(yield* power, true)) return true
    }
    return false
  })

  const failed = (deviceId: string, message: string, isUnreachable = false) =>
    new WakeError({ deviceId, message, isUnreachable })

  return {
    devices: [device],
    isPoweredOn: id =>
      id === device.id
        ? Effect.orElseSucceed(power, () => Option.none<boolean>())
        : Effect.succeed(Option.none()),
    wake: id =>
      id !== device.id
        ? Effect.fail(failed(id, 'Unknown device'))
        : Effect.gen(function* () {
            const maybeWasOn = yield* power
            const maybeOn = Option.isSome(maybeWasOn)
              ? maybeWasOn
              : yield* reach
            if (Option.isNone(maybeOn)) {
              return yield* failed(
                id,
                'The TV is asleep and off the network.',
                true,
              )
            }
            // Opening the app would press power again, so a TV that did not
            // come on is left for the next time it is asked.
            if (!maybeOn.value && !(yield* turnOn)) return
            if (!Option.contains(maybeWasOn, true)) yield* Effect.sleep(SETTLE)
            yield* home.callService('remote/turn_on', {
              entity_id: entityId,
              activity: launchUrl,
            })
          }).pipe(
            Effect.catchTag('HomeAssistantError', error =>
              Effect.fail(failed(id, error.message)),
            ),
          ),
  }
}

/** How long the app gets to connect before the TV is asked again. */
const ASK_AGAIN_AFTER = '20 seconds'
/** How often an unreachable TV is looked for. */
const REACH_POLL = '2 seconds'
/**
 * How many looks an unreachable TV gets before anyone is told: a sleeping TV
 * drops off the network for up to half a minute and comes back by itself.
 */
const LOOKS_BEFORE_TELLING = 12

/**
 * Wake a TV until something stops this: the caller does, once the app
 * connects or time is up. The TV is asked again while the app stays away,
 * which only opens the app when the TV is on. `onUnreachable` runs once when
 * the TV stays off the network, and it is asked as soon as it is back, so
 * turning it on by hand is enough for the music to start.
 */
export const keepWaking = (options: {
  readonly wake: Effect.Effect<void, WakeError>
  readonly isReachable: Effect.Effect<boolean>
  readonly onUnreachable: Effect.Effect<void>
}): Effect.Effect<never, WakeError> =>
  Effect.gen(function* () {
    let hasTold = false
    while (true) {
      const isAwake = yield* options.wake.pipe(
        Effect.as(true),
        Effect.catchIf(
          error => error.isUnreachable,
          () => Effect.succeed(false),
        ),
      )
      if (isAwake) {
        yield* Effect.sleep(ASK_AGAIN_AFTER)
        continue
      }
      let looks = 0
      while (!(yield* options.isReachable)) {
        if (!hasTold && looks >= LOOKS_BEFORE_TELLING) {
          hasTold = true
          yield* options.onUnreachable
        }
        looks += 1
        yield* Effect.sleep(REACH_POLL)
      }
      // Someone may have just turned it on by hand.
      yield* Effect.sleep(SETTLE)
    }
  })

export const TvWakerLive = Layer.effect(TvWaker)(
  Effect.gen(function* () {
    const id = yield* Config.String('TV_DEVICE_ID').pipe(
      Config.withDefault('tv'),
    )
    const name = yield* Config.String('TV_NAME').pipe(Config.withDefault('TV'))
    const launchUrl = yield* Config.String('TV_LAUNCH_URL').pipe(
      Config.withDefault('music://play'),
    )
    const maybeHomeAssistant = yield* Config.option(HomeAssistantConfig)

    return Option.match(maybeHomeAssistant, {
      onNone: () =>
        TvWaker.of({
          devices: [],
          wake: deviceId =>
            Effect.fail(
              new WakeError({
                deviceId,
                message: 'Waking the TV is not set up on the server.',
                isUnreachable: false,
              }),
            ),
          isPoweredOn: () => Effect.succeed(Option.none()),
        }),
      onSome: config =>
        TvWaker.of(
          makeTvWaker(homeAssistantAt(config.url, config.token), {
            device: { id, name },
            entityId: config.entityId,
            launchUrl,
            maybePowerEntityId: config.maybePowerEntityId,
          }),
        ),
    })
  }),
)
