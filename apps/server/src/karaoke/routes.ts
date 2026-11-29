import { Effect, Option, Schema } from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'

import { Tv } from '@music/shared'

import { VIDEO_ID, fileWithRanges } from '../audio.ts'
import { TimedLyrics } from '../lyrics/service.ts'
import { lyricsOf } from '../tvCatalog/mapping.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import type { KaraokePart } from './cache.ts'
import { chartOf } from './chart.ts'
import { Karaoke } from './service.ts'

/*
 * The TV's karaoke routes (listed in `packages/shared/src/tv.ts`):
 *
 *   POST /tv/karaoke/prepare             the songs to get ready, and how far each is
 *   GET  /tv/karaoke/chart               a made track's notes and its lyrics timed by word
 *   GET  /tv/karaoke/instrumental.m4a    a made track's instrumental, with byte ranges
 *   GET  /tv/karaoke/vocals.m4a          its vocals alone
 *
 * A track not made yet answers 404; the TV asks `prepare` first and fetches
 * only a `Ready` one.
 */

const SongParams = Schema.Struct({
  videoId: Schema.String.check(Schema.isPattern(VIDEO_ID)),
})

const encodeTracks = HttpServerResponse.schemaJson(Tv.TvKaraokeTracks)
const encodeChart = HttpServerResponse.schemaJson(Tv.TvKaraokeChart)

/**
 * `GET /tv/karaoke/chart?videoId=…`: worked out on each ask from the
 * track's pitch and the song's timed lyrics (both cached), in a few
 * milliseconds. A song whose lyrics can't be had gets its notes alone.
 */
export const KaraokeChartRoute = HttpRouter.use(router =>
  Effect.gen(function* () {
    const karaoke = yield* Karaoke
    const youTubeMusic = yield* YouTubeMusic
    const timedLyrics = yield* TimedLyrics
    yield* router.add(
      'GET',
      '/tv/karaoke/chart',
      Effect.gen(function* () {
        const params = yield* HttpServerRequest.schemaSearchParams(
          SongParams,
        ).pipe(Effect.option)
        if (Option.isNone(params)) {
          return HttpServerResponse.text('Needs a valid videoId', {
            status: 400,
          })
        }
        const { videoId } = params.value
        const maybeTrack = yield* karaoke.pitchTrack(videoId)
        if (Option.isNone(maybeTrack)) {
          return HttpServerResponse.text('No karaoke track yet', {
            status: 404,
          })
        }
        const lines = yield* youTubeMusic.getSong(videoId).pipe(
          Effect.flatMap(timedLyrics.withTimedLines),
          Effect.map(details => lyricsOf(details).lines),
          Effect.orElseSucceed(() => null),
        )
        return yield* encodeChart(
          chartOf(videoId, maybeTrack.value, lines),
        ).pipe(
          Effect.orElseSucceed(() =>
            HttpServerResponse.text('Could not encode the chart', {
              status: 500,
            }),
          ),
        )
      }),
    )
  }),
)

export const KaraokeRoutes = HttpRouter.use(router =>
  Effect.gen(function* () {
    const karaoke = yield* Karaoke

    yield* router.add(
      'POST',
      '/tv/karaoke/prepare',
      Effect.gen(function* () {
        const body = yield* HttpServerRequest.schemaBodyJson(
          Tv.TvKaraokePrepare,
        ).pipe(Effect.option)
        if (Option.isNone(body)) {
          return HttpServerResponse.text(
            'The body must be a TvKaraokePrepare',
            {
              status: 400,
            },
          )
        }
        const tracks = yield* karaoke.prepare(body.value.videoIds)
        return yield* encodeTracks({ tracks }).pipe(
          Effect.orElseSucceed(() =>
            HttpServerResponse.text('Could not encode the tracks', {
              status: 500,
            }),
          ),
        )
      }),
    )

    const servePart = (part: KaraokePart) =>
      Effect.gen(function* () {
        const request = yield* HttpServerRequest.HttpServerRequest
        const params = yield* HttpServerRequest.schemaSearchParams(
          SongParams,
        ).pipe(Effect.option)
        if (Option.isNone(params)) {
          return HttpServerResponse.text('Needs a valid videoId', {
            status: 400,
          })
        }
        const maybeFile = yield* karaoke.file(params.value.videoId, part)
        if (Option.isNone(maybeFile)) {
          return HttpServerResponse.text('No karaoke track yet', {
            status: 404,
          })
        }
        const { path, size } = maybeFile.value
        return yield* fileWithRanges(
          path,
          size,
          request.headers['range'],
          'audio/mp4',
        )
      })

    yield* router.add(
      'GET',
      '/tv/karaoke/instrumental.m4a',
      servePart('instrumental'),
    )
    yield* router.add('GET', '/tv/karaoke/vocals.m4a', servePart('vocals'))
  }),
)
