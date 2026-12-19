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
 * `remote.turn_on` with an `activity` turns the TV on and opens that deep
 * link; the TV app registers `music://`.
 *
 * That only works while the TV is on the network. A minute or so after it
 * turns off, this TV (a Skyworth SW-22NA) drops its Wi-Fi, and then nothing
 * sent over the network wakes it: not Wake-on-LAN, not a Cast (mDNS) query,
 * not a connection (tried on 2026-12-18). Home Assistant skips an entity it
 * can't reach and still answers 200, so this asks for the entity's state
 * first and says when the TV is out of reach. `TV_POWER_HA_ENTITY` names
 * something that can turn it on without the network, such as a script that
 * sends the remote's power code from an infrared blaster.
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

  /** Wait for a TV whose power button was just pressed; whether it came. */
  const waitForTv = Effect.gen(function* () {
    let offLooks = 0
    for (let look = 0; look < POWER_LOOKS; look++) {
      yield* Effect.sleep(POWER_POLL)
      const maybeOn = yield* power
      if (Option.contains(maybeOn, true)) return true
      offLooks = Option.isSome(maybeOn) ? offLooks + 1 : 0
      if (offLooks >= OFF_LOOKS) return true
    }
    return false
  })

  /** Whether the TV can be reached, after turning it on if need be. */
  const reach = Effect.gen(function* () {
    if (Option.isSome(yield* power)) return true
    if (Option.isNone(settings.maybePowerEntityId)) return false
    const powerEntityId = settings.maybePowerEntityId.value
    yield* home.callService(powerService(powerEntityId), {
      entity_id: powerEntityId,
    })
    return yield* waitForTv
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
            if (!(yield* reach)) {
              return yield* failed(
                id,
                'The TV is asleep and off the network.',
                true,
              )
            }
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
 * Wake a TV until something stops this: the caller does, once the app
 * connects or time is up. The TV is asked again while the app stays away,
 * which only opens the app when the TV is on. `onUnreachable` runs once when
 * the TV is off the network, and then it is asked as soon as it is back, so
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
      if (!hasTold) {
        hasTold = true
        yield* options.onUnreachable
      }
      while (!(yield* options.isReachable)) {
        yield* Effect.sleep(REACH_POLL)
      }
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
