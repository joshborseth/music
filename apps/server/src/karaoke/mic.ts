import { Context, Effect, Layer, Option, Queue, Schema, Scope } from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'
import type { Socket } from 'effect/socket'

import { Karaoke } from '@music/shared'

import { HOME_OWNER, ownerOf } from '../access/owner.ts'

/*
 * The singer's mic, passed from a phone to the TV (`packages/shared/src/
 * karaoke.ts`): the phone works out the singer's pitch and sends only the
 * numbers here, and every TV listening gets them as they come. One phone
 * holds the mic at a time: the last to say Hello. Only the home network's
 * guests and the owner sing to the TV, so a phone signed in as anyone else
 * is told so.
 */

/** Messages waiting for a slow socket, at most: older pitch is worth nothing. */
const MAILBOX_SIZE = 32
/** Samples in one message, at most: about three seconds of singing. */
const MAX_SAMPLES = 100
/** The longest name shown on the TV. */
const MAX_NAME = 30

const textDecoder = new TextDecoder()
const decodeMicMessage = Schema.decodeUnknownOption(
  Schema.fromJsonString(Schema.toCodecJson(Karaoke.MicMessage)),
)
const encodeStatus = Schema.encodeSync(
  Schema.fromJsonString(Schema.toCodecJson(Karaoke.MicStatus)),
)
const encodeTv = Schema.encodeSync(
  Schema.fromJsonString(Schema.toCodecJson(Karaoke.TvMicMessage)),
)

export class MicRelay extends Context.Service<
  MicRelay,
  {
    /** Serve a phone's mic socket, from a request by `owner`. */
    readonly phone: (
      socket: Socket.Socket,
      owner: string,
    ) => Effect.Effect<void, never, Scope.Scope>
    /** Serve a TV's listening socket. */
    readonly tv: (
      socket: Socket.Socket,
    ) => Effect.Effect<void, never, Scope.Scope>
  }
>()('music/MicRelay') {}

/** A name as the TV shows it: trimmed and short, or "Singer". */
export const singerName = (name: string): string => {
  const trimmed = name.trim().replace(/\s+/gu, ' ')
  return trimmed === '' ? 'Singer' : [...trimmed].slice(0, MAX_NAME).join('')
}

/** A message's samples, without any that can't be a reading. */
export const saneSamples = (
  samples: ReadonlyArray<Karaoke.MicSample>,
): Array<Karaoke.MicSample> =>
  samples
    .slice(-MAX_SAMPLES)
    .filter(
      ([msAgo, midi, level]) =>
        Number.isFinite(msAgo) &&
        msAgo >= 0 &&
        msAgo < 10_000 &&
        Number.isFinite(level) &&
        (midi === null || (Number.isFinite(midi) && midi > 0 && midi < 128)),
    )

interface Mailbox {
  readonly id: number
  readonly queue: Queue.Queue<string>
}

/** Writes each message the mailbox gets to the socket, and reads it until it closes. */
const serve = (
  socket: Socket.Socket,
  mailbox: Mailbox,
  onText: (text: string) => Effect.Effect<void>,
) =>
  Effect.gen(function* () {
    const writer = yield* socket.writer
    const reader = yield* socket.reader
    yield* Queue.take(mailbox.queue).pipe(
      Effect.flatMap(text => writer.write(text)),
      Effect.forever,
      Effect.ignore,
      Effect.forkScoped,
    )
    yield* Effect.gen(function* () {
      while (true) {
        const frames = yield* reader.pull
        for (const frame of frames) {
          yield* onText(
            typeof frame === 'string' ? frame : textDecoder.decode(frame),
          )
        }
      }
    }).pipe(Effect.ignore)
  }).pipe(Effect.ignore)

export const MicRelayLive = Layer.effect(MicRelay)(
  Effect.gen(function* () {
    let nextId = 0
    const listeners = new Map<number, Mailbox>()
    let singer = Option.none<{
      readonly mailbox: Mailbox
      readonly name: string
    }>()

    const send = (mailbox: Mailbox, text: string) =>
      Effect.asVoid(Queue.offer(mailbox.queue, text))
    const toTvs = (message: Karaoke.TvMicMessage) => {
      const text = encodeTv(message)
      return Effect.forEach(
        listeners.values(),
        mailbox => send(mailbox, text),
        {
          discard: true,
        },
      )
    }
    const status = (mailbox: Mailbox, message: string | null) =>
      send(
        mailbox,
        encodeStatus({
          _tag: 'Status',
          tvListening: listeners.size > 0,
          message,
        }),
      )
    /** Tell the singer's phone whether a TV listens, after a TV came or went. */
    const updateSinger = Effect.suspend(() =>
      Option.match(singer, {
        onNone: () => Effect.void,
        onSome: ({ mailbox }) => status(mailbox, null),
      }),
    )

    const mailbox = () =>
      Effect.map(Queue.sliding<string>(MAILBOX_SIZE), queue => ({
        id: nextId++,
        queue,
      }))

    const phone = (socket: Socket.Socket, owner: string) =>
      Effect.gen(function* () {
        const own = yield* mailbox()
        if (owner !== HOME_OWNER) {
          yield* status(own, 'Sing from the home Wi-Fi, where the TV is')
          yield* serve(socket, own, () => Effect.void).pipe(
            Effect.timeout('2 seconds'),
            Effect.ignore,
          )
          return
        }
        const isSinger = () =>
          Option.exists(singer, current => current.mailbox.id === own.id)
        yield* Effect.addFinalizer(() =>
          isSinger()
            ? Effect.sync(() => {
                singer = Option.none()
              }).pipe(Effect.andThen(toTvs({ _tag: 'Singer', name: null })))
            : Effect.void,
        )
        yield* status(own, null)
        yield* serve(socket, own, text =>
          Effect.gen(function* () {
            const maybeMessage = decodeMicMessage(text)
            if (Option.isNone(maybeMessage)) return
            const message = maybeMessage.value
            if (message._tag === 'Hello') {
              const name = singerName(message.name)
              const before = singer
              singer = Option.some({ mailbox: own, name })
              if (Option.isSome(before) && before.value.mailbox.id !== own.id) {
                yield* status(before.value.mailbox, `${name} took the mic`)
              }
              yield* toTvs({ _tag: 'Singer', name })
              yield* status(own, null)
              return
            }
            if (!isSinger()) return
            const samples = saneSamples(message.samples)
            if (samples.length > 0) yield* toTvs({ _tag: 'Pitch', samples })
          }),
        )
      })

    const tv = (socket: Socket.Socket) =>
      Effect.gen(function* () {
        const own = yield* mailbox()
        listeners.set(own.id, own)
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => listeners.delete(own.id)).pipe(
            Effect.andThen(updateSinger),
          ),
        )
        yield* send(
          own,
          encodeTv({
            _tag: 'Singer',
            name: Option.getOrNull(Option.map(singer, current => current.name)),
          }),
        )
        yield* updateSinger
        yield* serve(socket, own, () => Effect.void)
      })

    return MicRelay.of({ phone, tv })
  }),
)

/** `GET /karaoke/mic` (a phone) and `GET /tv/karaoke/listen` (a TV): WebSockets. */
export const MicRoutes = HttpRouter.use(router =>
  Effect.gen(function* () {
    const relay = yield* MicRelay
    yield* router.add(
      'GET',
      Karaoke.MIC_PATH,
      Effect.gen(function* () {
        const request = yield* HttpServerRequest.HttpServerRequest
        const socket = yield* Effect.orDie(request.upgrade)
        yield* relay.phone(socket, ownerOf(request.headers))
        return HttpServerResponse.empty()
      }),
    )
    yield* router.add(
      'GET',
      Karaoke.TV_LISTEN_PATH,
      Effect.gen(function* () {
        const request = yield* HttpServerRequest.HttpServerRequest
        const socket = yield* Effect.orDie(request.upgrade)
        yield* relay.tv(socket)
        return HttpServerResponse.empty()
      }),
    )
  }),
)
