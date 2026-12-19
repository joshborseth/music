import { Effect, Match, Option, Schema } from 'effect'
import {
  HttpPlatform,
  HttpRouter,
  HttpServerRequest,
  HttpServerResponse,
} from 'effect/http'

import { Tv } from '@music/shared'

import { VIDEO_ID, requestedBytes } from '../audio.ts'
import { type FilmStream, SongFilm } from './service.ts'

/*
 * The film's routes for the TV (`packages/shared/src/tv.ts`):
 *
 * `GET /tv/film?videoId=…[&from=<frame>][&lyrics=true]` answers the song's
 * `TvFilm`, with the song's lyrics drawn into it when asked for: `Ready`,
 * `Rendering` (playable up to `readyFrames` already), or `Queued` (asking
 * for a song with no film queues it first). The index starts at
 * frame `from`, so a TV following a film as it renders asks for only the
 * frames since its last ask. 404 means no film is coming: films are off on
 * this server, or the song's render failed lately; the TV keeps its live
 * scenes.
 *
 * `GET /tv/film.h264?videoId=…&engine=…&script=…&render=…` (the film's
 * `streamPath`) is its stream, with byte ranges. While the film renders, only whole frames can be read (the
 * rest answers 416, and the length in `content-range` is `*`); a stream
 * from another render or engine answers 404, and the TV asks for the film
 * again.
 */

const FilmParams = Schema.Struct({
  videoId: Schema.String.check(Schema.isPattern(VIDEO_ID)),
  from: Schema.optionalKey(Schema.NumberFromString),
  lyrics: Schema.optionalKey(Schema.Literals(['true', 'false'])),
})

const StreamParams = Schema.Struct({
  videoId: Schema.String.check(Schema.isPattern(VIDEO_ID)),
  engine: Schema.String,
  script: Schema.String,
  render: Schema.String,
})

const encodeFilm = HttpServerResponse.schemaJson(Tv.TvFilm)

const badRequest = HttpServerResponse.text('Needs a valid film to look up', {
  status: 400,
})
const noStream = HttpServerResponse.text('No such film stream', {
  status: 404,
})

/** The response for a Range header (or none) on a film's stream. */
export const streamResponse = (
  stream: FilmStream,
  range: string | undefined,
): Effect.Effect<
  HttpServerResponse.HttpServerResponse,
  never,
  HttpPlatform.HttpPlatform
> => {
  const { size } = stream
  const total = stream.isComplete ? String(size) : '*'
  const headers = {
    'accept-ranges': 'bytes',
    // A film being rendered is cut off if its render is stopped; only a
    // finished one may be kept.
    'cache-control': stream.isComplete ? 'public, max-age=86400' : 'no-store',
  }
  const body = (start: number, end: number, status: number) =>
    HttpServerResponse.file(stream.path, {
      contentType: 'video/h264',
      status,
      headers:
        status === 206
          ? { ...headers, 'content-range': `bytes ${start}-${end}/${total}` }
          : headers,
      offset: start,
      bytesToRead: end - start + 1,
    }).pipe(Effect.orElseSucceed(() => noStream))
  const unsatisfiable = Effect.succeed(
    HttpServerResponse.empty({
      status: 416,
      headers: { ...headers, 'content-range': `bytes */${size}` },
    }),
  )
  return Option.match(requestedBytes(range, size), {
    onNone: () => (size === 0 ? unsatisfiable : body(0, size - 1, 200)),
    onSome: Option.match({
      onNone: () => unsatisfiable,
      onSome: ({ start, end }) => body(start, end, 206),
    }),
  })
}

export const FilmRoutes = HttpRouter.use(router =>
  Effect.gen(function* () {
    const songFilm = yield* SongFilm
    const platform = yield* HttpPlatform.HttpPlatform

    yield* router.add(
      'GET',
      '/tv/film',
      Effect.gen(function* () {
        const params = yield* HttpServerRequest.schemaSearchParams(
          FilmParams,
        ).pipe(Effect.option)
        if (Option.isNone(params)) return badRequest
        const from = params.value.from ?? 0
        const answer = yield* songFilm.film(
          params.value.videoId,
          Number.isFinite(from) ? from : 0,
          params.value.lyrics === 'true',
        )
        return yield* Match.valueTags(answer, {
          Off: () =>
            Effect.succeed(
              HttpServerResponse.text('Films are off on this server', {
                status: 404,
              }),
            ),
          Failed: ({ message }) =>
            Effect.succeed(
              HttpServerResponse.text(`No film for this song: ${message}`, {
                status: 404,
              }),
            ),
          Film: ({ film }) =>
            encodeFilm(film, {
              headers: { 'cache-control': 'no-store' },
            }).pipe(
              Effect.orElseSucceed(() =>
                HttpServerResponse.text('Could not encode the film', {
                  status: 500,
                }),
              ),
            ),
        })
      }),
    )

    yield* router.add(
      'GET',
      '/tv/film.h264',
      Effect.gen(function* () {
        const params = yield* HttpServerRequest.schemaSearchParams(
          StreamParams,
        ).pipe(Effect.option)
        if (Option.isNone(params)) return badRequest
        const stream = yield* songFilm.stream(params.value)
        if (Option.isNone(stream)) return noStream
        const request = yield* HttpServerRequest.HttpServerRequest
        return yield* streamResponse(
          stream.value,
          request.headers['range'],
        ).pipe(Effect.provideService(HttpPlatform.HttpPlatform, platform))
      }),
    )
  }),
)
