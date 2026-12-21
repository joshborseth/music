import { Schema } from 'effect'
import { Tool, Toolkit } from 'effect/ai'

import { SCENES, VisualPlan } from '../film/plans.ts'

/*
 * What an agent can do with Joshify: find songs, read the library, play on
 * the TV, set its volume, plan how songs look there, and keep playlists. The descriptions are the agent's whole manual,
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

/** Songs by name, for an agent that has no ids. */
const SongNames = Schema.Array(Schema.String)
  .check(Schema.isMaxLength(MAX_QUERIES))
  .annotate({
    description:
      'Songs by name, each "title artist", in place of songIds. "found" in the answer says which song each one became: check it.',
  })

/** The song each name became. */
const Found = Schema.Array(
  Schema.Struct({ name: Schema.String, song: Schema.NullOr(AgentSong) }),
)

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
  description: `Turn the TV on, open Joshify on it, and play these songs in order, in place of whatever was queued. Waits up to 40 seconds for the sound to start. For songs known by name, one call is enough: send "songs" instead of songIds. With neither, the queue there is plays on, on the TV.
This makes sound in the person's home at once: use it only when they asked for music now.
Outcomes:
- "Playing": the TV reported the song moving.
- "Starting": the TV is still turning on or loading. Call get_status in 15 seconds.
- "TvAsleep": the TV is off the network and can't be turned on from here. Ask the person to press power on its remote; if they do within a minute, the music starts by itself. After that, call play_on_tv again without songIds.
- "Failed": it did not work, and "message" says what is known.`,
  parameters: Schema.Struct({
    songIds: Schema.optionalKey(SongIds),
    songs: Schema.optionalKey(SongNames),
    shuffle: Schema.optionalKey(Schema.Boolean).annotate({
      description: 'Play in a random order. False when left out.',
    }),
  }),
  success: Schema.Struct({
    outcome: Schema.Literals(['Playing', 'Starting', 'TvAsleep', 'Failed']),
    message: Schema.String,
    /** Songs that could not be found, and were left out. */
    missingSongIds: Schema.Array(Schema.String),
    found: Found,
    status: NowPlaying,
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

const AddToQueue = Tool.make('add_to_queue', {
  description: `Add songs to what is queued: right after the song playing ("next"), or after every song queued ("last"). Nothing that plays is interrupted. Takes songIds, or "songs" by name. Fails when nothing is queued: use play_on_tv for that.`,
  parameters: Schema.Struct({
    songIds: Schema.optionalKey(SongIds),
    songs: Schema.optionalKey(SongNames),
    placement: Schema.Literals(['next', 'last']),
  }),
  success: Schema.Struct({
    added: Schema.Number,
    missingSongIds: Schema.Array(Schema.String),
    found: Found,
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

const SetTvVolume = Tool.make('set_tv_volume', {
  description: `Set the TV's volume, from 0 (silent) to 1 (loudest): 0.15 is 15%. Nothing else about the music changes. Joshify must be open on the TV ("tv" is "Open" in get_status): use play_on_tv first when it isn't. For "a bit louder" or "quieter", read tvVolume from get_status and move it by about 0.05.
"confirmed" is true once the TV reported the new volume; "status" then shows it as tvVolume.`,
  parameters: Schema.Struct({
    level: Schema.Number.check(Schema.isBetween({ minimum: 0, maximum: 1 })),
  }),
  success: Schema.Struct({
    confirmed: Schema.Boolean,
    status: NowPlaying,
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

const GetStatus = Tool.make('get_status', {
  description: `What plays now and on what, what comes next, how long is left, and whether the TV is on.`,
  success: NowPlaying,
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

// LOOKS

const SongMapSection = Schema.Struct({
  startSeconds: Schema.Number,
  endSeconds: Schema.Number,
  kind: Schema.String,
  /** Sections with the same number sound alike. */
  alike: Schema.Number,
  /** How loud and busy, 0 to 1 within the song. */
  energy: Schema.Number,
})

const GetSongMap = Tool.make('get_song_map', {
  description: `How a song goes, for plan_visuals: its tempo, how hard it drives (0 to 1), its sections, where it lands after a build ("landings", "strength" 0 to 1), its climax, where it stops dead, its timed lyrics (each line's number, when it starts, and how often it is sung), and the plan it has now. Times are seconds into the song. The server listens to a song the first time, which can take up to a minute.
"lyrics" is empty when nobody has timed the song's lyrics; "canDrawLyrics" is false for scripts the TV's big letters lack. A line's start is known, the words inside it only when "wordsTimed" is true; otherwise its words arrive together, as a phrase.`,
  parameters: Schema.Struct({ songId: Schema.String }),
  success: Schema.Struct({
    song: AgentSong,
    tempo: Schema.Number,
    drive: Schema.Number,
    sections: Schema.Array(SongMapSection),
    landings: Schema.Array(
      Schema.Struct({ seconds: Schema.Number, strength: Schema.Number }),
    ),
    climax: Schema.NullOr(
      Schema.Struct({ startSeconds: Schema.Number, endSeconds: Schema.Number }),
    ),
    stops: Schema.Array(Schema.Number),
    lyrics: Schema.Array(
      Schema.Struct({
        line: Schema.Number,
        startSeconds: Schema.Number,
        text: Schema.String,
        timesSung: Schema.Number,
      }),
    ),
    wordsTimed: Schema.Boolean,
    canDrawLyrics: Schema.Boolean,
    plan: Schema.NullOr(VisualPlan),
  }),
  failure: AgentToolError,
})
  .annotate(Tool.Readonly, true)
  .annotate(Tool.Destructive, false)

const PlanVisuals = Tool.make('plan_visuals', {
  description: `Say how a song looks on the TV. The server draws the plan into the song's film ahead of time, so it costs the TV nothing. Makes no sound. Every part is optional, and what you leave out follows the music by itself, which already looks good: plan a song when you have an idea for it, or the person asked for a look.
Plan before play_on_tv. A song already playing keeps its look until it next plays.
Each call replaces the song's whole plan; a call with only the songId takes the plan away. Without a songId, sets intensity, lyrics, and lyricStyle for every song that doesn't have its own: use that when the person says what they like in general ("calmer", "lyrics only on the hook").
To plan well, read get_song_map, then:
- Save the big things for the big moments. A wild scene only lands after a calmer one, and words hit hardest when they were not there before: prefer the hook and a few lines that matter over all of them.
- Match the song. A hard hip-hop song: "slam", intensity 0.8 to 1. A slow one: "drift", 0.3 to 0.5.
- Give sections that sound alike the same scene, and change scene at a landing.
Scenes:
${SCENES.map(scene => `- ${scene.name}: ${scene.about}`).join('\n')}`,
  parameters: Schema.Struct({
    songId: Schema.optionalKey(Schema.String),
    ...VisualPlan.fields,
  }),
  success: Schema.Struct({
    message: Schema.String,
    /** The plan now kept, or null when it was taken away. */
    plan: Schema.NullOr(VisualPlan),
  }),
  failure: AgentToolError,
}).annotate(Tool.Destructive, false)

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
  SetTvVolume,
  GetStatus,
  GetSongMap,
  PlanVisuals,
  SavePlaylist,
)
