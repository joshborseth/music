import { Database } from 'bun:sqlite'
import { describe, expect, test } from 'bun:test'
import { Effect, Layer, Option, Schema, Stream } from 'effect'
import { McpProtocol, McpServer, McpTest } from 'effect/ai'

import {
  MusicNotFoundError,
  type Session,
  type Song,
  Tv,
  YouTubeMusicError,
} from '@music/shared'

import analysisFixture from '../../../../fixtures/tv/analysis.json'
import { SongAnalysis } from '../analysis/service.ts'
import { VisualPlans, makeVisualPlans } from '../film/plans.ts'
import { SongFilm, filmsOff } from '../film/service.ts'
import { TimedLyrics, withLines } from '../lyrics/service.ts'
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
import { WordTimes, wordTimesOff } from '../words/service.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import { AgentToolsLive, bestMatch } from './handlers.ts'
import { AgentTools } from './tools.ts'

const song = (videoId: string): Song => ({
  videoId,
  title: `Song ${videoId}`,
  artists: [{ maybeId: Option.none(), name: 'Artist' }],
  maybeAlbum: Option.none(),
  maybeDurationSeconds: Option.some(200),
  artwork: [],
})

const analysis = Schema.decodeUnknownSync(Tv.TvAnalysis)(analysisFixture)
const LINES = [
  { startSeconds: 1, text: 'Say it', words: [] },
  { startSeconds: 3, text: '', words: [] },
  { startSeconds: 4.5, text: 'Say it!', words: [] },
  { startSeconds: 6, text: 'Once', words: [] },
]

const down = () => Effect.fail(new YouTubeMusicError({ message: 'down' }))

/**
 * The tools over a real library and the real session rules, with a TV that
 * is `open` (Joshify plays what it is told), or `asleep` off the network.
 */
const setUp = (tv: 'open' | 'asleep') => {
  const lookups: Array<string> = []
  const sent: Array<ReadonlyArray<SessionMessage>> = []
  const replanned: Array<string | null> = []
  const volumesAsked: Array<number> = []
  let volume: number | null = tv === 'open' ? 0.1 : null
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
        volume,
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
      VisualPlans,
      VisualPlans.of(
        makeVisualPlans(new Database(':memory:', { strict: true })),
      ),
    ),
    Layer.succeed(
      SongFilm,
      SongFilm.of({
        ...filmsOff,
        replan: videoId => Effect.sync(() => void replanned.push(videoId)),
      }),
    ),
    Layer.succeed(
      SongAnalysis,
      SongAnalysis.of({
        analysis: () => Effect.succeed(analysis),
        loudness: () => Effect.die('not asked for'),
        knownLoudness: () => Effect.succeed(Option.none()),
        warm: () => Effect.void,
      }),
    ),
    Layer.succeed(
      TimedLyrics,
      TimedLyrics.of({
        withTimedLines: details =>
          Effect.succeed(withLines(details, Option.some(LINES))),
        warm: () => Effect.void,
      }),
    ),
    Layer.succeed(WordTimes, wordTimesOff),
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
        // The open TV answers at once with its new volume.
        setVolume: (deviceId, level) =>
          Effect.sync(() => {
            if (deviceId !== 'tv' || tv !== 'open') return false
            volumesAsked.push(level)
            volume = level
            return true
          }),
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
  return {
    withClient,
    lookups,
    sent,
    replanned,
    volumesAsked,
    model: () => model,
  }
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
    ).toEqual([
      'search_music',
      'get_songs',
      'get_library',
      'get_status',
      'get_song_map',
    ])
    expect(tools.length).toBe(11)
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

  test('play songs by name in one call, and say what each became', async () => {
    const { withClient, lookups, model } = setUp('open')
    const result = await withClient(client =>
      client.callTool({
        name: 'play_on_tv',
        arguments: { songs: ['Song b-2 Artist', 'c'] },
      }),
    )
    expect(result.structuredContent).toMatchObject({
      outcome: 'Playing',
      found: [
        { name: 'Song b-2 Artist', song: { songId: 'Song b-2 Artist-2' } },
        { name: 'c', song: { songId: 'c-1' } },
      ],
    })
    expect(lookups).toEqual([])
    expect(queueOf(model())).toEqual(['Song b-2 Artist-2', 'c-1'])
  })

  test('take the right version of a song named', () => {
    const named = (title: string, artist: string): Song => ({
      ...song(title),
      title,
      artists: [{ maybeId: Option.none(), name: artist }],
    })
    const matches = [
      named('Idk Idk (Karaoke)', 'Sing Along'),
      named('idk idk (sped up)', 'Jim Legxacy'),
      named("i don't know (feat. Dave)", 'Jim Legxacy'),
      named('idk idk', 'Jim Legxacy'),
    ]
    const titleOf = (name: string) =>
      Option.getOrNull(
        Option.map(bestMatch(name, matches), ({ title }) => title),
      )
    expect(titleOf('IDK IDK Jim Legxacy')).toBe('idk idk')
    expect(titleOf('idk idk sped up jim legxacy')).toBe('idk idk (sped up)')
    // Nothing by that title: the artist's first. Nothing at all: the first.
    expect(titleOf('father Jim Legxacy')).toBe('idk idk (sped up)')
    expect(titleOf('father')).toBe('Idk Idk (Karaoke)')
    expect(Option.isNone(bestMatch('father', []))).toBe(true)
  })

  test('read how a song goes, then plan its visuals', async () => {
    const { withClient, sent, replanned } = setUp('open')
    const plan = {
      intensity: 0.9,
      lyrics: 'lines',
      lyricLines: [2],
      lyricStyle: 'slam',
      scenes: [{ startSeconds: 4.5, scene: 'Lasers' }],
    }
    const [before, kept, after, gone] = await withClient(client =>
      Effect.all([
        client.callTool({
          name: 'get_song_map',
          arguments: { songId: 'abc123' },
        }),
        client.callTool({
          name: 'plan_visuals',
          arguments: { songId: 'abc123', ...plan },
        }),
        client.callTool({
          name: 'get_song_map',
          arguments: { songId: 'abc123' },
        }),
        client.callTool({
          name: 'plan_visuals',
          arguments: { songId: 'abc123' },
        }),
      ]),
    )
    expect(before.structuredContent).toMatchObject({
      song: { songId: 'abc123' },
      tempo: 120,
      drive: 0.62,
      sections: [
        { startSeconds: 0, kind: 'Intro', alike: 0 },
        { startSeconds: 4.5, kind: 'Drop', alike: 1 },
      ],
      lyrics: [
        { line: 0, text: 'Say it', timesSung: 2 },
        { line: 2, text: 'Say it!', timesSung: 2 },
        { line: 3, text: 'Once', timesSung: 1 },
      ],
      wordsTimed: false,
      canDrawLyrics: true,
      plan: null,
    })
    expect(kept.structuredContent).toMatchObject({ plan })
    expect(after.structuredContent).toMatchObject({ plan })
    expect(gone.structuredContent).toMatchObject({ plan: null })
    expect(replanned).toEqual(['abc123', 'abc123'])
    // Planning makes no sound.
    expect(sent).toEqual([])
  })

  test('plan every song at once, but only what fits every song', async () => {
    const { withClient, replanned } = setUp('open')
    const call = (args: Record<string, unknown>) =>
      withClient(client =>
        client.callTool({ name: 'plan_visuals', arguments: args }),
      )
    const usual = await call({ intensity: 0.4, lyrics: 'hook' })
    expect(usual.structuredContent).toMatchObject({
      plan: { intensity: 0.4, lyrics: 'hook' },
    })
    expect(replanned).toEqual([null])
    for (const wrong of [
      { scenes: [{ startSeconds: 0, scene: 'Coral' }] },
      { songId: 'abc123', lyrics: 'lines' },
      { songId: '../etc', intensity: 1 },
    ]) {
      expect((await call(wrong)).isError).toBe(true)
    }
    expect(replanned).toEqual([null])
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

  test('set the TV’s volume, and only while Joshify is open on it', async () => {
    const open = setUp('open')
    const result = await open.withClient(client =>
      client.callTool({ name: 'set_tv_volume', arguments: { level: 0.15 } }),
    )
    expect(result.structuredContent).toMatchObject({
      confirmed: true,
      status: { tv: 'Open', tvVolume: 0.15 },
    })
    expect(open.volumesAsked).toEqual([0.15])
    // A volume changes the device, not the session.
    expect(open.sent).toEqual([])
    const tooLoud = await open.withClient(client =>
      client.callTool({ name: 'set_tv_volume', arguments: { level: 15 } }),
    )
    expect(tooLoud.isError).toBe(true)
    expect(open.volumesAsked).toEqual([0.15])

    const asleep = setUp('asleep')
    const closed = await asleep.withClient(client =>
      client.callTool({ name: 'set_tv_volume', arguments: { level: 0.15 } }),
    )
    expect(closed.isError).toBe(true)
    expect(asleep.volumesAsked).toEqual([])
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
