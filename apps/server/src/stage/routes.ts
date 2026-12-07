import { Effect, Option, Schema } from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'

import { Tv } from '@music/shared'

import { VIDEO_ID } from '../audio.ts'
import { SongStage } from './service.ts'

/*
 * The stage's routes for the TV (`packages/shared/src/tv.ts`):
 * `GET /tv/stage?videoId=…` answers the song's `TvStage` once it is
 * rendered (404 until then: the TV shows its live visuals), and
 * `GET /tv/stage.h264?videoId=…` its stream.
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
        const maybeFile = yield* songStage.streamFile(maybeParams.value.videoId)
        if (Option.isNone(maybeFile)) return notYet
        return yield* HttpServerResponse.file(maybeFile.value, {
          contentType: 'video/h264',
          headers: { 'cache-control': 'public, max-age=86400' },
        }).pipe(Effect.orElseSucceed(() => notYet))
      }),
    )
  }),
)
