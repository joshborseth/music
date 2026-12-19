import { Schema } from 'effect'
import { Tool, Toolkit } from 'effect/ai'

/*
 * What an agent can do with Joshify: find songs, read the library, play on
 * the TV, and keep playlists. The descriptions are the agent's whole manual,
 * so they say what each tool needs and what its answer means. `handlers.ts`
 * carries them out, always in the owner's library and session (the TV's).
 *
 * Everything is plain JSON (nullable, never Option), and songs are named by
 * `songId` alone: the server keeps the rest.
 */

/** The most songs one call may play, queue, or save. */
export const MAX_SONGS = 200
/** The most searches one call may make. */
export const MAX_QUERIES = 40

/** Why a tool could not do what it was asked, in words for the agent. */
export class AgentToolError extends Schema.TaggedError<AgentToolError>()(
  'AgentToolError',
  { message: Schema.String },
) {}

export const AgentSong = Schema.Struct({
  songId: Schema.String,
  title: Schema.String,
  artists: Schema.String,
  album: Schema.NullOr(Schema.String),
  seconds: Schema.NullOr(Schema.Number),
})
export type AgentSong = typeof AgentSong.Type

const SongIds = Schema.Array(Schema.String).check(Schema.isMaxLength(MAX_SONGS))

// FINDING

const SearchMusic = Tool.make('search_music', {
  description: `Search YouTube Music. Send every search you need in one call: up to ${MAX_QUERIES} queries, answered in order.
For songs, write each query as "title artist" and check the artist of what comes back: the first match is usually the one, but not always.
Albums, artists, and playlists come back with an id for get_songs.`,
  parameters: Schema.Struct({
    queries: Schema.Array(Schema.String).check(
      Schema.isMinLength(1),
      Schema.isMaxLength(MAX_QUERIES),
    ),
    kind: Schema.optionalKey(
      Schema.Literals(['songs', 'albums', 'artists', 'playlists']),
    ).annotate({ description: 'What to look for. Songs when left out.' }),
    limit: Schema.optionalKey(
      Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 20 })),
    ).annotate({ description: 'Matches per query. 3 when left out.' }),
  }),
  success: Schema.Struct({
    results: Schema.Array(
      Schema.Struct({
        query: Schema.String,
        songs: Schema.Array(AgentSong),
        /** Albums, artists, or playlists, when those were asked for. */
        collections: Schema.Array(
          Schema.Struct({
            id: Schema.String,
            title: Schema.String,
            detail: Schema.String,
          }),
        ),
        /** Why this one query failed; the others still stand. */
        error: Schema.NullOr(Schema.String),
      }),
    ),
  }),
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

const GetSongs = Tool.make('get_songs', {
  description: `List the songs of one thing. "from" says what "id" is:
- "album", "artist" (their top songs), or "playlist": an id from search_music.
- "radio": a songId. Gives songs like that one, good for finding things the person may not know.
- "my_playlist": an id from get_library.
- "liked": the person's Liked songs. Needs no id.`,
  parameters: Schema.Struct({
    from: Schema.Literals([
      'album',
      'artist',
      'playlist',
      'radio',
      'my_playlist',
      'liked',
    ]),
    id: Schema.optionalKey(Schema.String),
    limit: Schema.optionalKey(
      Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: MAX_SONGS })),
    ).annotate({ description: 'The most songs to list. 50 when left out.' }),
  }),
  success: Schema.Struct({
    title: Schema.String,
    /** How many songs there are, past the limit too. */
    total: Schema.Number,
    songs: Schema.Array(AgentSong),
  }),
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

const GetLibrary = Tool.make('get_library', {
  description: `What the person listens to: their playlists, saved albums, followed artists, the songs they play most (with how many times), and the songs they played last (newest first). Read it before choosing songs for them.`,
  success: Schema.Struct({
    playlists: Schema.Array(
      Schema.Struct({
        id: Schema.String,
        title: Schema.String,
        description: Schema.NullOr(Schema.String),
        songCount: Schema.Number,
        minutes: Schema.Number,
      }),
    ),
    savedAlbums: Schema.Array(
      Schema.Struct({
        id: Schema.String,
        title: Schema.String,
        artists: Schema.String,
      }),
    ),
    followedArtists: Schema.Array(
      Schema.Struct({ id: Schema.String, name: Schema.String }),
    ),
    mostPlayed: Schema.Array(
      Schema.Struct({ song: AgentSong, plays: Schema.Number }),
    ),
    recentlyPlayed: Schema.Array(AgentSong),
  }),
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

// PLAYING

export const NowPlaying = Schema.Struct({
  playing: Schema.Boolean,
  song: Schema.NullOr(AgentSong),
  positionSeconds: Schema.Number,
  /** The device the music is on, or null when it has none. */
  device: Schema.NullOr(Schema.String),
  /** The next songs, up to 25 of them. */
  upNext: Schema.Array(AgentSong),
  /** How many songs people queued are still to come. */
  songsLeft: Schema.Number,
  /** How long those and the rest of this song take. */
  minutesLeft: Schema.Number,
  /** When the queue ends, similar songs play on. */
  autoplay: Schema.Boolean,
  shuffle: Schema.Boolean,
  repeat: Schema.Literals(['Off', 'All', 'One']),
  /**
   * `Open`: Joshify is open on it. `Waking`: it was asked to turn on.
   * `On`: it is on without Joshify. `Standby`: off, and can be turned on
   * from here. `Asleep`: off and off the network. `None`: no TV is set up.
   */
  tv: Schema.Literals(['Open', 'Waking', 'On', 'Standby', 'Asleep', 'None']),
  /** The TV's volume from 0 to 1, or null while Joshify is closed on it. */
  tvVolume: Schema.NullOr(Schema.Number),
})
export type NowPlaying = typeof NowPlaying.Type

const PlayOnTv = Tool.make('play_on_tv', {
  description: `Turn the TV on, open Joshify on it, and play these songs in order, in place of whatever was queued. Waits up to 40 seconds for the sound to start. With no songIds, the queue there is plays on, on the TV.
This makes sound in the person's home at once: use it only when they asked for music now.
Outcomes:
- "Playing": the TV reported the song moving.
- "Starting": the TV is still turning on or loading. Call get_status in 15 seconds.
- "TvAsleep": the TV is off the network and can't be turned on from here. Ask the person to press power on its remote; if they do within a minute, the music starts by itself. After that, call play_on_tv again without songIds.
- "Failed": it did not work, and "message" says what is known.`,
  parameters: Schema.Struct({
    songIds: Schema.optionalKey(SongIds),
    shuffle: Schema.optionalKey(Schema.Boolean).annotate({
      description: 'Play in a random order. False when left out.',
    }),
  }),
  success: Schema.Struct({
    outcome: Schema.Literals(['Playing', 'Starting', 'TvAsleep', 'Failed']),
    message: Schema.String,
    /** Songs that could not be found, and were left out. */
    missingSongIds: Schema.Array(Schema.String),
    status: NowPlaying,
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

const AddToQueue = Tool.make('add_to_queue', {
  description: `Add songs to what is queued: right after the song playing ("next"), or after every song queued ("last"). Nothing that plays is interrupted. Fails when nothing is queued: use play_on_tv for that.`,
  parameters: Schema.Struct({
    songIds: SongIds,
    placement: Schema.Literals(['next', 'last']),
  }),
  success: Schema.Struct({
    added: Schema.Number,
    missingSongIds: Schema.Array(Schema.String),
    status: NowPlaying,
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

const ControlPlayback = Tool.make('control_playback', {
  description: `Pause, resume, or skip, on whichever device has the music. "clear_queue" removes the queued songs still to come; the song playing goes on.`,
  parameters: Schema.Struct({
    action: Schema.Literals([
      'pause',
      'resume',
      'next',
      'previous',
      'clear_queue',
    ]),
  }),
  success: NowPlaying,
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

const GetStatus = Tool.make('get_status', {
  description: `What plays now and on what, what comes next, how long is left, and whether the TV is on.`,
  success: NowPlaying,
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

// KEEPING

const SavePlaylist = Tool.make('save_playlist', {
  description: `Keep songs as a playlist in the person's library. With a title, makes a new playlist. With a playlistId from get_library, adds them to the end of that one, and leaves out songs it already has. Give one or the other.`,
  parameters: Schema.Struct({
    title: Schema.optionalKey(Schema.String),
    playlistId: Schema.optionalKey(Schema.String),
    description: Schema.optionalKey(Schema.String).annotate({
      description: 'One line about a new playlist.',
    }),
    songIds: SongIds.check(Schema.isMinLength(1)),
  }),
  success: Schema.Struct({
    playlistId: Schema.String,
    title: Schema.String,
    songCount: Schema.Number,
    missingSongIds: Schema.Array(Schema.String),
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

export const AgentTools = Toolkit.make(
  SearchMusic,
  GetSongs,
  GetLibrary,
  PlayOnTv,
  AddToQueue,
  ControlPlayback,
  GetStatus,
  SavePlaylist,
)
