import { Array, Clock, Effect, Option, Schedule, pipe } from 'effect'

import {
  LIKED_PLAYLIST_ID,
  type LyricLine,
  type MusicNotFoundError,
  type PlaylistStoreError,
  type Session,
  type Song,
  type YouTubeMusicError,
} from '@music/shared'

import { HOME_OWNER } from '../access/owner.ts'
import { SongAnalysis } from '../analysis/service.ts'
import { VIDEO_ID } from '../audio.ts'
import { VisualPlans, isForEverySong } from '../film/plans.ts'
import { canDrawLyrics } from '../film/script.ts'
import { SongFilm } from '../film/service.ts'
import { loadSongRadio } from '../homeSources.ts'
import { TimedLyrics } from '../lyrics/service.ts'
import { Libraries } from '../playlists/libraries.ts'
import { type Playback, SessionHub } from '../session/hub.ts'
import { TvWaker } from '../session/wake.ts'
import { artistNames, toQueueTrack } from '../tvCatalog/mapping.ts'
import { WordTimes } from '../words/service.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import {
  type AgentSong,
  AgentToolError,
  AgentTools,
  type NowPlaying,
} from './tools.ts'

/*
 * The agents' tools (`tools.ts`), carried out in the owner's library and the
 * owner's session, which is the TV's. Songs the tools have shown are
 * remembered by id, so playing them needs no further lookups.
 */

const DEFAULT_MATCHES = 3
const DEFAULT_SONGS = 50
/** How many requests to YouTube one call makes at once. */
const LOOKUPS = 4
/** How many songs to remember; past it the oldest are forgotten. */
const REMEMBERED_SONGS = 5000
const HISTORY_LISTED = 50
const UP_NEXT_LISTED = 25

/** How long `get_song_map` waits for a song to be downloaded and heard. */
const MAP_WAIT = '90 seconds'

/** How long `play_on_tv` waits to hear the TV play, and how often it looks. */
const PLAY_WAIT_MS = 40_000
const PLAY_LOOK_EVERY = '500 millis'

/** How long `set_tv_volume` waits for the TV to report its new volume. */
const VOLUME_WAIT_MS = 3_000
const VOLUME_LOOK_EVERY = '100 millis'
/** How close a reported volume must be to count as the one asked for. */
const VOLUME_TOLERANCE = 0.005

const fail = (message: string) => new AgentToolError({ message })

/** What went wrong, for the agent. */
const toToolError = (
  error: MusicNotFoundError | PlaylistStoreError | YouTubeMusicError,
): AgentToolError =>
  fail(
    error._tag === 'MusicNotFoundError'
      ? `Nothing was found with the id ${error.id}.`
      : error._tag === 'YouTubeMusicError'
        ? `YouTube Music did not answer: ${error.message}`
        : `The library could not be read or changed: ${error.message}`,
  )

const toAgentSong = (song: Song): AgentSong => ({
  songId: song.videoId,
  title: song.title,
  artists: artistNames(song.artists),
  album: Option.getOrNull(Option.map(song.maybeAlbum, ({ name }) => name)),
  seconds: Option.getOrNull(song.maybeDurationSeconds),
})

const trackToAgentSong = (track: Session.QueueTrack): AgentSong => ({
  songId: track.videoId,
  title: track.title,
  artists: track.artists,
  album: track.album,
  seconds: track.durationSeconds,
})

const detail = (parts: ReadonlyArray<Option.Option<string>>): string =>
  pipe(parts, Array.getSomes, Array.join(' · '))

// SONGS BY NAME

const toHundredths = (value: number): number => Math.round(value * 100) / 100

/** A name's words, as they are compared. */
const wordsOf = (text: string): ReadonlyArray<string> =>
  text
    .normalize('NFKD')
    .toLowerCase()
    .replace(/[\p{M}'’]/gu, '')
    .split(/[^\p{L}\p{N}]+/u)
    .filter(word => word !== '')

/** Words a title may have that nobody says. */
const UNSAID = new Set(['feat', 'ft', 'with', 'remaster', 'remastered'])

/**
 * The song "title artist" means, of a search's matches: the first by that
 * artist whose title says nothing the name doesn't ("sped up", "karaoke"),
 * or else the first by that artist, or else the first.
 */
export const bestMatch = (
  name: string,
  songs: ReadonlyArray<Song>,
): Option.Option<Song> => {
  const said = new Set(wordsOf(name))
  const byArtist = songs.filter(song =>
    song.artists.some(artist => {
      const words = wordsOf(artist.name)
      return words.length > 0 && words.every(word => said.has(word))
    }),
  )
  const exact = byArtist.find(song => {
    const credited = new Set(song.artists.flatMap(({ name }) => wordsOf(name)))
    return wordsOf(song.title).every(
      word => said.has(word) || credited.has(word) || UNSAID.has(word),
    )
  })
  return Option.fromNullishOr(exact ?? byArtist[0] ?? songs[0])
}

// STATUS

/** Where the song is now: the session's anchor, moved on while it plays. */
const positionAt = (state: Session.SessionState, now: number): number =>
  state.playing
    ? state.positionSeconds + Math.max(0, now - state.positionAt) / 1000
    : state.positionSeconds

const tvState = (
  maybeTv: Option.Option<Session.Device>,
  maybeOn: Option.Option<boolean>,
): NowPlaying['tv'] => {
  if (Option.isNone(maybeTv)) return 'None'
  if (maybeTv.value.online) return 'Open'
  if (maybeTv.value.waking) return 'Waking'
  return Option.match(maybeOn, {
    onNone: () => 'Asleep',
    onSome: on => (on ? 'On' : 'Standby'),
  })
}

export const toNowPlaying = (
  state: Session.SessionState,
  tvId: Option.Option<string>,
  maybeTvOn: Option.Option<boolean>,
  now: number,
): NowPlaying => {
  const index = state.queue.findIndex(
    entry => entry.entryId === state.currentEntryId,
  )
  const current = state.queue[index]
  const upcoming = index < 0 ? [] : state.queue.slice(index + 1)
  const queued = upcoming.filter(entry => !entry.autoplay)
  const position = current === undefined ? 0 : positionAt(state, now)
  const secondsLeft =
    Math.max(0, (current?.track.durationSeconds ?? 0) - position) +
    queued.reduce((sum, entry) => sum + (entry.track.durationSeconds ?? 0), 0)
  const maybeTv = Option.flatMap(tvId, id =>
    Array.findFirst(state.devices, device => device.id === id),
  )
  return {
    playing: state.playing,
    song: current === undefined ? null : trackToAgentSong(current.track),
    positionSeconds: Math.round(position),
    device:
      state.devices.find(device => device.id === state.activeDeviceId)?.name ??
      null,
    upNext: upcoming
      .slice(0, UP_NEXT_LISTED)
      .map(entry => trackToAgentSong(entry.track)),
    songsLeft: queued.length,
    minutesLeft: Math.round(secondsLeft / 60),
    autoplay: state.autoplay,
    shuffle: state.shuffle,
    repeat: state.repeat,
    tv: tvState(maybeTv, maybeTvOn),
    tvVolume: Option.getOrNull(
      Option.flatMap(maybeTv, tv => Option.fromNullishOr(tv.volume)),
    ),
  }
}

// PLAYING ON THE TV

export type PlayOutcome = 'Playing' | 'Starting' | 'TvAsleep' | 'Failed'

/**
 * How playing on the TV is going, from the session and the TV's own reports:
 * `Playing` only once two reports since `since` show the song moving, so a
 * song that only says it plays does not count. `None` while it is too early
 * to tell.
 */
export const playOutcome = (
  playback: Playback,
  tvId: string,
  since: number,
  maybeFirstSeconds: Option.Option<number>,
): Option.Option<PlayOutcome> => {
  const { state, maybeProgress, unreachable } = playback
  if (unreachable.includes(tvId)) return Option.some('TvAsleep')
  if (!state.playing || state.activeDeviceId !== tvId) {
    return Option.some('Failed')
  }
  const isMoving = Option.exists(
    maybeProgress,
    progress =>
      progress.deviceId === tvId &&
      progress.entryId === state.currentEntryId &&
      progress.at > since &&
      Option.exists(
        maybeFirstSeconds,
        first => progress.positionSeconds > first,
      ),
  )
  return isMoving ? Option.some('Playing') : Option.none()
}

const PLAY_MESSAGES: Readonly<Record<PlayOutcome, string>> = {
  Playing: 'The TV is playing.',
  Starting:
    'The TV is still turning on or loading the song. Call get_status in 15 seconds.',
  TvAsleep:
    'The TV is asleep and off the network, so it can’t be turned on from here. Ask the person to press power on its remote. Within about a minute of this call the music then starts by itself; after that, call play_on_tv again without songIds.',
  Failed:
    'The TV did not start the music: it did not open Joshify, or something else paused or moved the music.',
}

export const AgentToolsLive = AgentTools.toLayer(
  Effect.gen(function* () {
    const youTubeMusic = yield* YouTubeMusic
    const libraries = yield* Libraries
    const hub = yield* SessionHub
    const waker = yield* TvWaker
    const songAnalysis = yield* SongAnalysis
    const songFilm = yield* SongFilm
    const timedLyrics = yield* TimedLyrics
    const wordTimes = yield* WordTimes
    const visualPlans = yield* VisualPlans
    const tvId = Option.map(
      Option.fromNullishOr(waker.devices[0]),
      device => device.id,
    )
    const library = Effect.mapError(libraries.of(HOME_OWNER), toToolError)

    /** The songs the tools have shown, the latest last. */
    const remembered = new Map<string, Song>()
    const show = (songs: ReadonlyArray<Song>): ReadonlyArray<AgentSong> =>
      songs.map(song => {
        remembered.delete(song.videoId)
        remembered.set(song.videoId, song)
        const [oldest] = remembered.keys()
        if (remembered.size > REMEMBERED_SONGS && oldest !== undefined) {
          remembered.delete(oldest)
        }
        return toAgentSong(song)
      })

    /** The songs with these ids, in order, and the ids nothing has. */
    const songsOf = (songIds: ReadonlyArray<string>) =>
      Effect.forEach(
        songIds,
        songId => {
          const known = remembered.get(songId)
          return known !== undefined
            ? Effect.succeed(Option.some(known))
            : youTubeMusic.getSong(songId).pipe(
                Effect.map(({ song }) => Option.some(song)),
                Effect.catchTag('MusicNotFoundError', () =>
                  Effect.succeed(Option.none<Song>()),
                ),
                Effect.mapError(toToolError),
              )
        },
        { concurrency: LOOKUPS },
      ).pipe(
        Effect.map(found => ({
          songs: Array.getSomes(found),
          missingSongIds: songIds.filter((_, index) =>
            Option.isNone(found[index] ?? Option.none()),
          ),
        })),
        Effect.filterOrFail(
          ({ songs }) => songs.length > 0 || songIds.length === 0,
          () =>
            fail(
              'None of those songIds were found. Use ids from search_music, get_songs, or get_library.',
            ),
        ),
      )

    /** The songs an agent named, by id or by name, in order. */
    const songsAskedFor = (
      songIds: ReadonlyArray<string> | undefined,
      names: ReadonlyArray<string> | undefined,
    ) =>
      Effect.gen(function* () {
        if (songIds !== undefined && names !== undefined) {
          return yield* fail('Send songIds or songs, not both.')
        }
        if (names === undefined) {
          return { ...(yield* songsOf(songIds ?? [])), found: [] }
        }
        const matches = yield* Effect.forEach(
          names,
          name =>
            youTubeMusic.searchSongs(name).pipe(
              Effect.map(songs => bestMatch(name, songs)),
              Effect.mapError(toToolError),
            ),
          { concurrency: LOOKUPS },
        )
        const songs = Array.getSomes(matches)
        if (songs.length === 0 && names.length > 0) {
          return yield* fail('None of those songs were found.')
        }
        show(songs)
        return {
          songs,
          missingSongIds: [],
          found: names.map((name, index) => ({
            name,
            song: Option.getOrNull(
              Option.map(matches[index] ?? Option.none(), toAgentSong),
            ),
          })),
        }
      })

    const status = Effect.gen(function* () {
      const maybeTvOn = yield* Option.match(tvId, {
        onNone: () => Effect.succeed(Option.none<boolean>()),
        onSome: waker.isPoweredOn,
      })
      const { state } = yield* hub.playback
      return toNowPlaying(
        state,
        tvId,
        maybeTvOn,
        yield* Clock.currentTimeMillis,
      )
    })

    /** Watch the TV until it plays, can't, or time is up. */
    const watchTv = (tv: string, since: number) =>
      Effect.gen(function* () {
        let maybeFirstSeconds = Option.none<number>()
        const look = Effect.gen(function* () {
          const playback = yield* hub.playback
          const outcome = playOutcome(playback, tv, since, maybeFirstSeconds)
          const { maybeProgress, state } = playback
          maybeFirstSeconds = Option.orElse(maybeFirstSeconds, () =>
            Option.map(
              Option.filter(
                maybeProgress,
                progress =>
                  progress.deviceId === tv &&
                  progress.entryId === state.currentEntryId &&
                  progress.at > since,
              ),
              ({ positionSeconds }) => positionSeconds,
            ),
          )
          return outcome
        })
        const maybeOutcome = yield* look.pipe(
          Effect.repeat({
            schedule: Schedule.spaced(PLAY_LOOK_EVERY),
            until: Option.isSome,
          }),
          Effect.timeoutOption(PLAY_WAIT_MS),
        )
        return Option.getOrElse(
          Option.flatten(maybeOutcome),
          (): PlayOutcome => 'Starting',
        )
      })

    const search = (
      kind: 'songs' | 'albums' | 'artists' | 'playlists',
      query: string,
      limit: number,
    ) => {
      const none: {
        readonly songs: ReadonlyArray<AgentSong>
        readonly collections: ReadonlyArray<{
          readonly id: string
          readonly title: string
          readonly detail: string
        }>
      } = { songs: [], collections: [] }
      switch (kind) {
        case 'songs':
          return Effect.map(youTubeMusic.searchSongs(query), songs => ({
            ...none,
            songs: show(songs.slice(0, limit)),
          }))
        case 'albums':
          return Effect.map(youTubeMusic.searchAlbums(query), albums => ({
            ...none,
            collections: albums.slice(0, limit).map(album => ({
              id: album.id,
              title: album.title,
              detail: detail([
                Option.some(artistNames(album.artists)),
                album.maybeKind,
                album.maybeYear,
              ]),
            })),
          }))
        case 'artists':
          return Effect.map(youTubeMusic.searchArtists(query), artists => ({
            ...none,
            collections: artists.slice(0, limit).map(artist => ({
              id: artist.id,
              title: artist.name,
              detail: detail([artist.maybeAudience]),
            })),
          }))
        case 'playlists':
          return Effect.map(youTubeMusic.searchPlaylists(query), playlists => ({
            ...none,
            collections: playlists.slice(0, limit).map(playlist => ({
              id: playlist.id,
              title: playlist.title,
              detail: detail([playlist.maybeSubtitle]),
            })),
          }))
      }
    }

    /** The title and songs of what `get_songs` was asked for. */
    const songsFrom = (
      from: 'album' | 'artist' | 'playlist' | 'radio' | 'my_playlist' | 'liked',
      id: string,
    ): Effect.Effect<
      { readonly title: string; readonly songs: ReadonlyArray<Song> },
      MusicNotFoundError | PlaylistStoreError | YouTubeMusicError
    > => {
      switch (from) {
        case 'album':
          return Effect.map(youTubeMusic.getAlbum(id), page => ({
            title: page.album.title,
            songs: page.tracks,
          }))
        case 'artist':
          return Effect.map(youTubeMusic.getArtistOverview(id), page => ({
            title: page.artist.name,
            songs: page.topSongs,
          }))
        case 'playlist':
          return Effect.map(youTubeMusic.getPlaylist(id), page => ({
            title: page.playlist.title,
            songs: page.tracks,
          }))
        case 'radio':
          return libraries.of(HOME_OWNER).pipe(
            Effect.flatMap(store => loadSongRadio(store, youTubeMusic, id)),
            Effect.map(songs => ({ title: 'Songs like it', songs })),
          )
        case 'my_playlist':
        case 'liked':
          return libraries.of(HOME_OWNER).pipe(
            Effect.flatMap(store =>
              store.playlist(from === 'liked' ? LIKED_PLAYLIST_ID : id),
            ),
            Effect.map(({ playlist, songs }) => ({
              title: playlist.title,
              songs,
            })),
          )
      }
    }

    return AgentTools.of({
      search_music: ({ queries, kind = 'songs', limit = DEFAULT_MATCHES }) =>
        Effect.forEach(
          queries,
          query =>
            search(kind, query, limit).pipe(
              Effect.map(found => ({ query, ...found, error: null })),
              Effect.catchTag('YouTubeMusicError', error =>
                Effect.succeed({
                  query,
                  songs: [],
                  collections: [],
                  error: toToolError(error).message,
                }),
              ),
            ),
          { concurrency: LOOKUPS },
        ).pipe(Effect.map(results => ({ results }))),

      get_songs: ({ from, id, limit = DEFAULT_SONGS }) =>
        id === undefined && from !== 'liked'
          ? Effect.fail(fail(`"${from}" needs an id.`))
          : songsFrom(from, id ?? LIKED_PLAYLIST_ID).pipe(
              Effect.map(({ title, songs }) => ({
                title,
                total: songs.length,
                songs: show(songs.slice(0, limit)),
              })),
              Effect.mapError(toToolError),
            ),

      get_library: () =>
        Effect.gen(function* () {
          const store = yield* libraries.of(HOME_OWNER)
          const mine = yield* store.library()
          const mostPlayed = yield* store.mostPlayed(HISTORY_LISTED)
          const recent = yield* store.recentlyPlayed(HISTORY_LISTED)
          show(mostPlayed.map(({ song }) => song))
          return {
            playlists: mine.playlists.map(playlist => ({
              id: playlist.id,
              title: playlist.title,
              description: Option.getOrNull(playlist.maybeDescription),
              songCount: playlist.songCount,
              minutes: Math.round(playlist.totalSeconds / 60),
            })),
            savedAlbums: mine.albums.map(album => ({
              id: album.id,
              title: album.title,
              artists: artistNames(album.artists),
            })),
            followedArtists: mine.artists.map(({ id, name }) => ({ id, name })),
            mostPlayed: mostPlayed.map(({ song, playCount }) => ({
              song: toAgentSong(song),
              plays: playCount,
            })),
            recentlyPlayed: show(recent),
          }
        }).pipe(Effect.mapError(toToolError)),

      play_on_tv: ({ songIds, songs: names, shuffle = false }) =>
        Effect.gen(function* () {
          if (Option.isNone(tvId)) {
            return yield* fail('No TV is set up on the server.')
          }
          const tv = tvId.value
          const { songs, missingSongIds, found } = yield* songsAskedFor(
            songIds,
            names,
          )
          const before = yield* hub.playback
          if (songs.length === 0 && before.state.currentEntryId === null) {
            return yield* fail(
              'Nothing is queued, so send songIds or songs to play.',
            )
          }
          const since = yield* Clock.currentTimeMillis
          // NOTE: `Wake` first: it marks the TV as coming, so it stays the
          // player while it is still off.
          yield* hub.control([
            { _tag: 'Wake', deviceId: tv },
            { _tag: 'Transfer', deviceId: tv },
            songs.length > 0
              ? {
                  _tag: 'PlayQueue',
                  tracks: songs.map(toQueueTrack),
                  startIndex: 0,
                  playingFrom: null,
                  shuffle,
                }
              : { _tag: 'Resume' },
          ])
          yield* Effect.logInfo('An agent plays on the TV', {
            songs: songs.length,
          })
          const outcome = yield* watchTv(tv, since)
          return {
            outcome,
            message: PLAY_MESSAGES[outcome],
            missingSongIds,
            found,
            status: yield* status,
          }
        }),

      add_to_queue: ({ songIds, songs: names, placement }) =>
        Effect.gen(function* () {
          const { songs, missingSongIds, found } = yield* songsAskedFor(
            songIds,
            names,
          )
          const { state } = yield* hub.playback
          if (state.currentEntryId === null) {
            return yield* fail('Nothing is queued. Use play_on_tv to start.')
          }
          yield* hub.control([
            {
              _tag: 'Enqueue',
              tracks: songs.map(toQueueTrack),
              placement: placement === 'next' ? 'Next' : 'Last',
            },
          ])
          return {
            added: songs.length,
            missingSongIds,
            found,
            status: yield* status,
          }
        }),

      control_playback: ({ action }) =>
        Effect.gen(function* () {
          const { state } = yield* hub.playback
          const player = state.devices.find(
            device => device.id === state.activeDeviceId,
          )
          if (state.currentEntryId === null) {
            return yield* fail('Nothing is queued. Use play_on_tv to start.')
          }
          // NOTE: anything that starts the music needs a device to play it,
          // or the session would play on with nobody listening.
          if (
            action !== 'pause' &&
            action !== 'clear_queue' &&
            player?.online !== true
          ) {
            return yield* fail(
              'The device that had the music is gone. Use play_on_tv without songIds to play on, on the TV.',
            )
          }
          switch (action) {
            case 'pause':
              yield* hub.control([{ _tag: 'Pause' }])
              break
            case 'resume':
              yield* hub.control([{ _tag: 'Resume' }])
              break
            case 'next':
              yield* hub.control([{ _tag: 'Next' }])
              break
            case 'previous':
              yield* hub.control([{ _tag: 'Previous' }])
              break
            case 'clear_queue':
              yield* hub.control([{ _tag: 'ClearUpcoming' }])
              break
          }
          return yield* status
        }),

      set_tv_volume: ({ level }) =>
        Effect.gen(function* () {
          if (Option.isNone(tvId)) {
            return yield* fail('No TV is set up on the server.')
          }
          const tv = tvId.value
          const asked = yield* hub.setVolume(tv, level)
          if (!asked) {
            return yield* fail(
              'Joshify is not open on the TV, so its volume can’t be set. Use play_on_tv first.',
            )
          }
          yield* Effect.logInfo('An agent set the TV’s volume', { level })
          const reported = hub.playback.pipe(
            Effect.map(({ state }) =>
              state.devices.some(
                device =>
                  device.id === tv &&
                  device.volume !== null &&
                  Math.abs(device.volume - level) < VOLUME_TOLERANCE,
              ),
            ),
          )
          const confirmed = yield* reported.pipe(
            Effect.repeat({
              schedule: Schedule.spaced(VOLUME_LOOK_EVERY),
              until: done => done,
            }),
            Effect.timeoutOption(VOLUME_WAIT_MS),
            Effect.map(Option.getOrElse(() => false)),
          )
          return { confirmed, status: yield* status }
        }),

      get_status: () => status,

      get_song_map: ({ songId }) =>
        Effect.gen(function* () {
          if (!VIDEO_ID.test(songId)) {
            return yield* fail(`"${songId}" is not a songId.`)
          }
          const details = yield* youTubeMusic
            .getSong(songId)
            .pipe(Effect.mapError(toToolError))
          const [analysis, sung] = yield* Effect.all(
            [
              songAnalysis.analysis(songId).pipe(
                Effect.mapError(error =>
                  fail(`The song could not be listened to: ${error.message}`),
                ),
                Effect.timeoutOrElse({
                  duration: MAP_WAIT,
                  orElse: () =>
                    Effect.fail(
                      fail('The server is still listening. Try again soon.'),
                    ),
                }),
              ),
              timedLyrics.withTimedLines(details),
            ],
            { concurrency: 'unbounded' },
          )
          const written = sung.maybeLyrics.pipe(
            Option.flatMap(lyrics => lyrics.maybeLines),
            Option.getOrElse((): ReadonlyArray<LyricLine> => []),
          )
          const lines = Option.getOrElse(
            yield* wordTimes.known(songId, written),
            () => written,
          )
          const said = lines.map(line => wordsOf(line.text).join(' '))
          const { choreography } = analysis
          const [song = toAgentSong(details.song)] = show([details.song])
          return {
            song,
            tempo: Math.round(analysis.tempo),
            drive: toHundredths(analysis.drive),
            sections: analysis.sections.map(section => ({
              startSeconds: toHundredths(section.startSeconds),
              endSeconds: toHundredths(section.endSeconds),
              kind: section.kind,
              alike: section.group,
              energy: toHundredths(section.energy),
            })),
            landings: choreography.builds.map(build => ({
              seconds: toHundredths(build.landSeconds),
              strength: toHundredths(build.strength),
            })),
            climax:
              choreography.climax === null
                ? null
                : {
                    startSeconds: toHundredths(
                      choreography.climax.startSeconds,
                    ),
                    endSeconds: toHundredths(choreography.climax.endSeconds),
                  },
            stops: analysis.stops.map(stop => toHundredths(stop.startSeconds)),
            lyrics: lines.flatMap((line, index) =>
              said[index] === ''
                ? []
                : [
                    {
                      line: index,
                      startSeconds: toHundredths(line.startSeconds),
                      text: line.text,
                      timesSung: said.filter(other => other === said[index])
                        .length,
                    },
                  ],
            ),
            wordsTimed: lines.some(line => line.words.length > 0),
            canDrawLyrics: canDrawLyrics(lines),
            plan: Option.getOrNull(yield* visualPlans.kept(songId)),
          }
        }),

      plan_visuals: ({ songId, ...plan }) =>
        Effect.gen(function* () {
          if (songId !== undefined && !VIDEO_ID.test(songId)) {
            return yield* fail(`"${songId}" is not a songId.`)
          }
          if (songId === undefined && !isForEverySong(plan)) {
            return yield* fail(
              'scenes, keyWords, and lyricLines are about one song: send its songId.',
            )
          }
          if (plan.lyrics === 'lines' && (plan.lyricLines ?? []).length === 0) {
            return yield* fail('"lines" needs lyricLines from get_song_map.')
          }
          const planned = Object.keys(plan).length > 0
          yield* visualPlans.keep(songId ?? null, plan)
          yield* songFilm.replan(songId ?? null)
          yield* Effect.logInfo('An agent planned visuals', {
            song: songId ?? 'every song',
            ...plan,
          })
          const which =
            songId === undefined
              ? 'every song without its own plan'
              : 'this song'
          return {
            message: planned
              ? `Kept for ${which}. A song playing now changes the next time it plays.`
              : `The plan for ${which} is taken away.`,
            plan: planned ? plan : null,
          }
        }),

      save_playlist: ({ title, playlistId, description, songIds }) =>
        Effect.gen(function* () {
          const store = yield* library
          const name = title?.trim() ?? ''
          if ((name === '') === (playlistId === undefined)) {
            return yield* fail(
              'Give a title for a new playlist, or the playlistId of one to add to.',
            )
          }
          const { songs, missingSongIds } = yield* songsOf(songIds)
          const edited = yield* store
            .edit(
              playlistId === undefined
                ? { _tag: 'Create', title: name, songs }
                : { _tag: 'AddSongs', playlistId, songs },
            )
            .pipe(Effect.mapError(toToolError))
          if (Option.isNone(edited.maybePlaylist)) {
            return yield* fail('The playlist was not saved.')
          }
          const { playlist } = edited.maybePlaylist.value
          if (playlistId === undefined && description !== undefined) {
            yield* store
              .edit({
                _tag: 'SetDescription',
                playlistId: playlist.id,
                description,
              })
              .pipe(Effect.mapError(toToolError))
          }
          return {
            playlistId: playlist.id,
            title: playlist.title,
            songCount: playlist.songCount,
            missingSongIds,
          }
        }),
    })
  }),
)
