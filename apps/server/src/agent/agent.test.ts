import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { Effect, Layer, Option, Schema, Stream } from 'effect'
import { McpProtocol, McpServer, McpTest } from 'effect/ai'

import {
  MusicNotFoundError,
  type Session,
  type Song,
  YouTubeMusicError,
} from '@music/shared'

import { Libraries } from '../playlists/libraries.ts'
import { makePlaylistStore } from '../playlists/store.ts'
import { type Playback, SessionHub } from '../session/hub.ts'
import {
  type Model,
  type SessionMessage,
  initialModel,
  toSessionState,
  updateAll,
} from '../session/model.ts'
import { TvWaker } from '../session/wake.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import { AgentToolsLive } from './handlers.ts'
import { AgentTools } from './tools.ts'

const song = (videoId: string): Song => ({
  videoId,
  title: `Song ${videoId}`,
  artists: [{ maybeId: Option.none(), name: 'Artist' }],
  maybeAlbum: Option.none(),
  maybeDurationSeconds: Option.some(200),
  artwork: [],
})

const down = () => Effect.fail(new YouTubeMusicError({ message: 'down' }))

/**
 * The tools over a real library and the real session rules, with a TV that
 * is `open` (Joshify plays what it is told), or `asleep` off the network.
 */
const setUp = (tv: 'open' | 'asleep') => {
  const lookups: Array<string> = []
  const sent: Array<ReadonlyArray<SessionMessage>> = []
  let id = 0
  const store = makePlaylistStore(new Database(':memory:'), {
    now: () => 1_000,
    newId: () => `p${id++}`,
  })
  let model: Model = initialModel
  let heard = 0
  const playback = (): Playback => ({
    state: toSessionState(model, [
      {
        id: 'tv',
        name: 'TV',
        kind: 'Tv',
        online: tv === 'open',
        waking: model.waking.includes('tv'),
        poweredOn: null,
        volume: null,
      },
    ]),
    maybeProgress:
      tv === 'open' && model.playing && model.currentEntryId !== null
        ? Option.some({
            deviceId: 'tv',
            entryId: model.currentEntryId,
            positionSeconds: heard++,
            at: Date.now() + 1,
          })
        : Option.none(),
    unreachable: tv === 'asleep' ? model.waking : [],
  })
  const services = Layer.mergeAll(
    Layer.succeed(
      YouTubeMusic,
      YouTubeMusic.of({
        searchSongs: query =>
          query === 'broken'
            ? down()
            : Effect.succeed([song(`${query}-1`), song(`${query}-2`)]),
        searchArtists: down,
        searchAlbums: down,
        searchPlaylists: down,
        searchTopResult: down,
        searchSuggestions: down,
        getMoodsAndGenres: down,
        getMood: down,
        getSong: videoId => {
          lookups.push(videoId)
          return videoId.startsWith('missing')
            ? Effect.fail(new MusicNotFoundError({ id: videoId }))
            : Effect.succeed({
                song: song(videoId),
                maybeViewCount: Option.none(),
                maybeLyrics: Option.none(),
              })
        },
        getUpNext: down,
        getDurationSeconds: down,
        getArtist: down,
        getArtistOverview: down,
        getAlbum: down,
        getPlaylist: down,
        getSongForVideo: () => Effect.succeed(Option.none()),
        getAlbumSongsForVideos: down,
        getRadio: down,
        getLoudnessLufs: down,
        searchVideos: down,
      }),
    ),
    Layer.succeed(
      Libraries,
      Libraries.of({
        of: () => Effect.succeed(store),
        remove: () => Effect.void,
      }),
    ),
    Layer.succeed(
      TvWaker,
      TvWaker.of({
        devices: [{ id: 'tv', name: 'TV' }],
        wake: () => Effect.void,
        isPoweredOn: () =>
          Effect.succeed(tv === 'open' ? Option.some(true) : Option.none()),
      }),
    ),
    Layer.succeed(
      SessionHub,
      SessionHub.of({
        handle: () => Effect.void,
        states: Stream.empty,
        quietSince: Effect.succeed(null),
        forget: () => Effect.void,
        playback: Effect.sync(playback),
        control: messages =>
          Effect.sync(() => {
            sent.push(messages)
            model = updateAll(model, messages, {
              now: Date.now(),
              senderId: 'tv',
              isOnline: () => tv === 'open',
              isWakeable: () => true,
              makeEntryId: () => `e${id++}`,
              random: () => 0,
            }).model
          }),
      }),
    ),
  )
  const registrations = McpServer.toolkit(AgentTools).pipe(
    Layer.provide(AgentToolsLive),
    Layer.provide(services),
  )
  const withClient = <A, E>(
    use: (client: McpTest.Client) => Effect.Effect<A, E>,
  ) =>
    Effect.runPromise(
      McpTest.makeClient(registrations, {
        protocols: [McpProtocol.v2025_11_25],
      }).pipe(Effect.flatMap(use), Effect.scoped),
    )
  return { withClient, lookups, sent, model: () => model }
}

const queueOf = (state: Pick<Session.SessionState, 'queue'>) =>
  state.queue.map(entry => entry.track.videoId)

describe('the agents’ tools', () => {
  test('say which only read, and take an object each', async () => {
    const { withClient } = setUp('open')
    const { tools } = await withClient(client => client.listTools())
    expect(
      tools
        .filter(tool => tool.annotations?.readOnlyHint === true)
        .map(tool => tool.name),
    ).toEqual(['search_music', 'get_songs', 'get_library', 'get_status'])
    expect(tools.length).toBe(8)
  })

  test('search many songs at once, and one failure spoils nothing', async () => {
    const { withClient } = setUp('open')
    const result = await withClient(client =>
      client.callTool({
        name: 'search_music',
        arguments: { queries: ['a', 'broken'], limit: 1 },
      }),
    )
    expect(result.structuredContent).toEqual({
      results: [
        {
          query: 'a',
          songs: [
            {
              songId: 'a-1',
              title: 'Song a-1',
              artists: 'Artist',
              album: null,
              seconds: 200,
            },
          ],
          collections: [],
          error: null,
        },
        {
          query: 'broken',
          songs: [],
          collections: [],
          error: 'YouTube Music did not answer: down',
        },
      ],
    })
  })

  test('play on the TV, looking up only songs not shown before', async () => {
    const { withClient, lookups, sent, model } = setUp('open')
    const result = await withClient(client =>
      Effect.andThen(
        client.callTool({
          name: 'search_music',
          arguments: { queries: ['a'] },
        }),
        client.callTool({
          name: 'play_on_tv',
          arguments: { songIds: ['a-2', 'missing', 'b', 'a-1'] },
        }),
      ),
    )
    expect(result.structuredContent).toMatchObject({
      outcome: 'Playing',
      missingSongIds: ['missing'],
      status: { playing: true, songsLeft: 2, tv: 'Open', device: 'TV' },
    })
    expect(lookups).toEqual(['missing', 'b'])
    expect(queueOf(model())).toEqual(['a-2', 'b', 'a-1'])
    expect(sent.length).toBe(1)
  })

  test('say at once when the TV is asleep, with the queue waiting', async () => {
    const { withClient, model } = setUp('asleep')
    const result = await withClient(client =>
      client.callTool({ name: 'play_on_tv', arguments: { songIds: ['a'] } }),
    )
    expect(result.structuredContent).toMatchObject({ outcome: 'TvAsleep' })
    expect(model().waking).toEqual(['tv'])
    expect(queueOf(model())).toEqual(['a'])
  })

  test('never start music nobody plays', async () => {
    const { withClient, sent } = setUp('asleep')
    for (const call of [
      { name: 'play_on_tv', arguments: {} },
      { name: 'play_on_tv', arguments: { songIds: ['missing'] } },
      {
        name: 'add_to_queue',
        arguments: { songIds: ['a'], placement: 'last' },
      },
      { name: 'control_playback', arguments: { action: 'resume' } },
    ]) {
      const result = await withClient(client => client.callTool(call))
      expect(result.isError).toBe(true)
    }
    expect(sent).toEqual([])
  })

  test('make a playlist, then add to it', async () => {
    const { withClient } = setUp('open')
    const [made, added, both] = await withClient(client =>
      Effect.gen(function* () {
        const first = yield* client.callTool({
          name: 'save_playlist',
          arguments: {
            title: 'Night',
            description: 'Slow ones',
            songIds: ['a', 'b'],
          },
        })
        const { playlistId } = yield* Schema.decodeUnknownEffect(
          Schema.Struct({ playlistId: Schema.String }),
        )(first.structuredContent)
        return [
          first,
          yield* client.callTool({
            name: 'save_playlist',
            arguments: { playlistId, songIds: ['b', 'c'] },
          }),
          yield* client.callTool({
            name: 'save_playlist',
            arguments: { playlistId, title: 'Night', songIds: ['b'] },
          }),
        ] as const
      }),
    )
    expect(made.structuredContent).toMatchObject({
      title: 'Night',
      songCount: 2,
    })
    expect(added.structuredContent).toMatchObject({ songCount: 3 })
    expect(both.isError).toBe(true)
  })
})
