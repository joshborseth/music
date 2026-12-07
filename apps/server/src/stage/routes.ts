import { Effect, Option, Schema } from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'

import { Tv } from '@music/shared'

import { VIDEO_ID, requestedBytes } from '../audio.ts'
import { SongStage } from './service.ts'

/*
 * The stage's routes for the TV (`packages/shared/src/tv.ts`):
 * `GET /tv/stage?videoId=…` answers the song's `TvStage` once it is
 * rendered (404 until then: the TV shows its live visuals), and
 * `GET /tv/stage.h264?videoId=…` its stream, with byte ranges: the TV
 * fetches it a couple of seconds at a time, from the frame it needs
 * (`TvStage.offsets`).
 */

const SongParams = Schema.Struct({
  videoId: Schema.String.check(Schema.isPattern(VIDEO_ID)),
  v: Schema.optionalKey(Schema.String),
})

const encodeStage = HttpServerResponse.schemaJson(Tv.TvStage)

export const StageRoutes = HttpRouter.use(router =>
  Effect.gen(function* () {
    const songStage = yield* SongStage
    const params = HttpServerRequest.schemaSearchParams(SongParams).pipe(
      Effect.option,
    )
    const badRequest = HttpServerResponse.text('Needs a valid videoId', {
      status: 400,
    })
    const notYet = HttpServerResponse.text('No stage for this song yet', {
      status: 404,
    })

    yield* router.add(
      'GET',
      '/tv/stage',
      Effect.gen(function* () {
        const maybeParams = yield* params
        if (Option.isNone(maybeParams)) return badRequest
        const maybeStage = yield* songStage.stage(maybeParams.value.videoId)
        if (Option.isNone(maybeStage)) return notYet
        return yield* encodeStage(maybeStage.value).pipe(
          Effect.orElseSucceed(() =>
            HttpServerResponse.text('Could not encode the stage', {
              status: 500,
            }),
          ),
        )
      }),
    )

    yield* router.add(
      'GET',
      '/tv/stage.h264',
      Effect.gen(function* () {
        const maybeParams = yield* params
        if (Option.isNone(maybeParams)) return badRequest
        const videoId = maybeParams.value.videoId
        const [maybeFile, maybeStage] = yield* Effect.all([
          songStage.streamFile(videoId),
          songStage.stage(videoId),
        ])
        if (Option.isNone(maybeFile) || Option.isNone(maybeStage)) {
          return notYet
        }
        const size = maybeStage.value.offsets.at(-1) ?? 0
        const request = yield* HttpServerRequest.HttpServerRequest
        const headers = {
          'accept-ranges': 'bytes',
          'cache-control': 'public, max-age=86400',
        }
        const body = (start: number, end: number, status: number) =>
          HttpServerResponse.file(maybeFile.value, {
            contentType: 'video/h264',
            status,
            headers:
              status === 206
                ? {
                    ...headers,
                    'content-range': `bytes ${start}-${end}/${size}`,
                  }
                : headers,
            offset: start,
            bytesToRead: end - start + 1,
          }).pipe(Effect.orElseSucceed(() => notYet))
        return yield* Option.match(
          requestedBytes(request.headers['range'], size),
          {
            onNone: () => body(0, size - 1, 200),
            onSome: Option.match({
              onNone: () =>
                Effect.succeed(
                  HttpServerResponse.empty({
                    status: 416,
                    headers: { 'content-range': `bytes */${size}` },
                  }),
                ),
              onSome: ({ start, end }) => body(start, end, 206),
            }),
          },
        )
      }),
    )
  }),
)
