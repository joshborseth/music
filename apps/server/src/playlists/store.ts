import { Database } from 'bun:sqlite'
import {
  Array,
  Config,
  Context,
  Effect,
  FileSystem,
  Layer,
  Match,
  Option,
  Path,
  Result,
  Schema,
  String,
  pipe,
} from 'effect'

import {
  AlbumSummary,
  ArtistSummary,
  LIKED_PLAYLIST_ID,
  type LibrarySong,
  MAX_PLAYLIST_DESCRIPTION_LENGTH,
  MAX_PLAYLIST_TITLE_LENGTH,
  MusicNotFoundError,
  type MyLibrary,
  type MyPlaylistDetails,
  type MyPlaylistSummary,
  type PlaylistEdit,
  type PlaylistEditResult,
  PlaylistStoreError,
  Song,
  mosaicCovers,
} from '@music/shared'

import { commitWithoutWaiting } from '../sqlite.ts'
import { cleanVideoTitle } from '../youtubeMusic/mapping.ts'

const LIKED_TITLE = 'Liked Songs'
const UNTITLED = 'Untitled playlist'

/** How far down a playlist to look for the mosaic's covers. */
const COVER_SEARCH_DEPTH = 24

/**
 * Bumped whenever the tables change. Each step in MIGRATIONS takes the file
 * from the version before it.
 */
const MIGRATIONS: ReadonlyArray<string> = [
  `
  CREATE TABLE playlists (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
  ) STRICT;

  CREATE TABLE playlist_songs (
    playlist_id TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    video_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    duration_seconds REAL,
    song TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, video_id)
  ) STRICT;

  CREATE INDEX playlist_songs_by_position
    ON playlist_songs (playlist_id, position);
  `,
  `
  CREATE TABLE play_history (
    video_id TEXT PRIMARY KEY,
    song TEXT NOT NULL,
    played_at INTEGER NOT NULL,
    play_count INTEGER NOT NULL
  ) STRICT;

  CREATE INDEX play_history_by_time ON play_history (played_at);
  `,
  `
  CREATE TABLE saved_albums (
    album_id TEXT PRIMARY KEY,
    album TEXT NOT NULL,
    saved_at INTEGER NOT NULL
  ) STRICT;

  CREATE TABLE followed_artists (
    artist_id TEXT PRIMARY KEY,
    artist TEXT NOT NULL,
    followed_at INTEGER NOT NULL
  ) STRICT;
  `,
  `
  UPDATE playlists SET title = 'Liked Songs' WHERE id = 'liked';
  `,
  `
  ALTER TABLE playlists ADD COLUMN description TEXT;
  ALTER TABLE playlists ADD COLUMN cover_video_id TEXT;
  `,
  `
  CREATE TABLE repairs (
    name TEXT PRIMARY KEY,
    done_at INTEGER NOT NULL
  ) STRICT;
  `,
]

/** Songs the play history keeps; older plays drop off. */
export const PLAY_HISTORY_SIZE = 200

// ROWS

/** A song is kept as JSON, so a playlist page needs no trip to YouTube. */
const SongJson = Schema.fromJsonString(Schema.toCodecJson(Song))
const encodeSong = Schema.encodeSync(SongJson)
const decodeSong = Schema.decodeUnknownOption(SongJson)

/**
 * A song kept in a playlist, Liked Songs, or the play history. Songs saved
 * before the app swapped music videos for their songs kept the video's
 * title, so it is cleaned on the way out: "Geese - Taxes (Official Music
 * Video)" shows as "Taxes".
 */
const decodeStoredSong = (json: string): Option.Option<Song> =>
  Option.map(decodeSong(json), song => ({
    ...song,
    title: cleanVideoTitle(song.title, song.artists),
  }))

/** Saved albums and followed artists are kept whole too, as JSON. */
const AlbumJson = Schema.fromJsonString(Schema.toCodecJson(AlbumSummary))
const encodeAlbum = Schema.encodeSync(AlbumJson)
const decodeAlbum = Schema.decodeUnknownOption(AlbumJson)

const ArtistJson = Schema.fromJsonString(Schema.toCodecJson(ArtistSummary))
const encodeArtist = Schema.encodeSync(ArtistJson)
const decodeArtist = Schema.decodeUnknownOption(ArtistJson)

const SummaryRow = Schema.Struct({
  id: Schema.String,
  title: Schema.String,
  description: Schema.NullOr(Schema.String),
  cover_video_id: Schema.NullOr(Schema.String),
  created_at: Schema.Number,
  updated_at: Schema.Number,
  played_at: Schema.NullOr(Schema.Number),
  song_count: Schema.Number,
  total_seconds: Schema.Number,
})
type SummaryRow = typeof SummaryRow.Type

const SongRow = Schema.Struct({ song: Schema.String })
const AddedSongRow = Schema.Struct({
  song: Schema.String,
  added_at: Schema.Number,
})

const PlayedRow = Schema.Struct({
  song: Schema.String,
  play_count: Schema.Number,
})
const PlayedAtRow = Schema.Struct({
  song: Schema.String,
  played_at: Schema.Number,
})
const AlbumRow = Schema.Struct({ album: Schema.String })
const ArtistRow = Schema.Struct({ artist: Schema.String })
const VideoIdRow = Schema.Struct({ video_id: Schema.String })
const IdRow = Schema.Struct({ id: Schema.String })
const HistoryRow = Schema.Struct({
  video_id: Schema.String,
  song: Schema.String,
})
const PositionRow = Schema.Struct({ position: Schema.NullOr(Schema.Number) })
const VersionRow = Schema.Struct({ user_version: Schema.Number })

const decodeRows =
  <A, I>(schema: Schema.Codec<A, I>) =>
  (rows: ReadonlyArray<unknown>): ReadonlyArray<A> =>
    Schema.decodeUnknownSync(Schema.Array(schema))(rows)

// TITLES

/** A title as it is kept: trimmed, not empty, and not too long. */
export const normalizeTitle = (title: string): string =>
  pipe(
    String.trim(title),
    Option.liftPredicate(String.isNonEmpty),
    Option.map(trimmed => trimmed.slice(0, MAX_PLAYLIST_TITLE_LENGTH).trim()),
    Option.getOrElse(() => UNTITLED),
  )

/** A description as it is kept: trimmed and not too long, or none. */
export const normalizeDescription = (
  description: string,
): Option.Option<string> =>
  pipe(
    String.trim(description),
    Option.liftPredicate(String.isNonEmpty),
    Option.map(trimmed =>
      trimmed.slice(0, MAX_PLAYLIST_DESCRIPTION_LENGTH).trim(),
    ),
  )

/**
 * When something last played, by its id, from the play history newest
 * first: each id keeps its first, latest, time.
 */
const latestPlays = (
  plays: ReadonlyArray<Readonly<{ ids: ReadonlyArray<string>; at: number }>>,
): { readonly [id: string]: number } =>
  Object.fromEntries(
    Array.flatMap(Array.reverse(plays), ({ ids, at }) =>
      Array.map(ids, (id): readonly [string, number] => [id, at]),
    ),
  )

/** What makes two videos one song: its title and artists, in any case. */
const sameSongKey = (song: Song): string =>
  [song.title, ...Array.map(song.artists, ({ name }) => name)]
    .join('\n')
    .toLocaleLowerCase()

// SERVICE

export interface PlaylistStoreShape {
  readonly library: () => Effect.Effect<MyLibrary, PlaylistStoreError>
  /**
   * Every song in my playlists and Liked Songs, each once, the latest added
   * first.
   */
  readonly librarySongs: () => Effect.Effect<
    ReadonlyArray<LibrarySong>,
    PlaylistStoreError
  >
  readonly playlist: (
    playlistId: string,
  ) => Effect.Effect<MyPlaylistDetails, MusicNotFoundError | PlaylistStoreError>
  readonly edit: (
    edit: PlaylistEdit,
  ) => Effect.Effect<
    PlaylistEditResult,
    MusicNotFoundError | PlaylistStoreError
  >
  /** Notes that `song` played, on any device. */
  readonly recordPlay: (song: Song) => Effect.Effect<void, PlaylistStoreError>
  /** The songs played most recently, newest first, each once. */
  readonly recentlyPlayed: (
    limit: number,
  ) => Effect.Effect<ReadonlyArray<Song>, PlaylistStoreError>
  /**
   * The songs played most often, with how many times, the most played
   * first (the latest played first on a tie).
   */
  readonly mostPlayed: (
    limit: number,
  ) => Effect.Effect<ReadonlyArray<PlayedSong>, PlaylistStoreError>
  /**
   * The music videos in the play history, newest first: plays kept before
   * the app swapped videos for their songs (#73), whose cover is a frame of
   * the video (`isVideoCover`).
   */
  readonly historyVideos: () => Effect.Effect<
    ReadonlyArray<Song>,
    PlaylistStoreError
  >
  /**
   * Puts `song` in the play history in place of the music video `videoId`,
   * keeping the latest time either played and adding up their plays.
   */
  readonly replaceInHistory: (
    videoId: string,
    song: Song,
  ) => Effect.Effect<void, PlaylistStoreError>
  /**
   * The albums of the songs kept in playlists, Liked songs, and the play
   * history, each once.
   */
  readonly keptAlbumIds: () => Effect.Effect<
    ReadonlyArray<string>,
    PlaylistStoreError
  >
  /**
   * Puts each song in `songs` in place of the music video whose id it is
   * kept by, in every playlist, Liked songs, and the play history. A
   * playlist that has the song already keeps that one alone. Returns how
   * many places changed.
   */
  readonly replaceVideos: (
    songs: ReadonlyMap<string, Song>,
  ) => Effect.Effect<number, PlaylistStoreError>
  /** Whether the one-time repair `name` has run on this library. */
  readonly hasRepaired: (
    name: string,
  ) => Effect.Effect<boolean, PlaylistStoreError>
  /** Notes that the one-time repair `name` has run on this library. */
  readonly markRepaired: (
    name: string,
  ) => Effect.Effect<void, PlaylistStoreError>
}

/**
 * Whether a song's cover is a music video's frame, 16:9, where a song's
 * cover is square.
 */
export const isVideoCover = (song: Song): boolean =>
  Array.some(song.artwork, ({ width, height }) => width > height)

/** A song from the play history and how many times it played. */
export type PlayedSong = Readonly<{ song: Song; playCount: number }>

/**
 * The playlists made in the app, Liked songs, the albums saved and artists
 * followed, and what played lately, kept in one SQLite file on the server.
 */
export class PlaylistStore extends Context.Service<
  PlaylistStore,
  PlaylistStoreShape
>()('PlaylistStore') {}

const errorMessage = (cause: unknown): string =>
  cause instanceof Error ? cause.message : globalThis.String(cause)

const migrate = (db: Database): void => {
  commitWithoutWaiting(db, 'Kept')
  db.run('PRAGMA foreign_keys = ON')
  const [versionRow] = decodeRows(VersionRow)(
    db.query('PRAGMA user_version').all(),
  )
  const version = versionRow?.user_version ?? 0
  db.transaction(() => {
    Array.forEach(MIGRATIONS.slice(version), step => db.run(step))
    db.run(`PRAGMA user_version = ${MIGRATIONS.length}`)
  })()
}

/**
 * Builds the store on an open database. `now` and `newId` are passed in so
 * tests can fix them.
 */
export const makePlaylistStore = (
  db: Database,
  options: Readonly<{ now: () => number; newId: () => string }>,
): PlaylistStoreShape => {
  migrate(db)

  const ensureLiked = (): void => {
    const now = options.now()
    db.query(
      `INSERT OR IGNORE INTO playlists (id, title, created_at, updated_at)
       VALUES (?, ?, ?, ?)`,
    ).run(LIKED_PLAYLIST_ID, LIKED_TITLE, now, now)
  }
  ensureLiked()

  const songsOf = (
    playlistId: string,
    limit: number = -1,
  ): ReadonlyArray<Song> =>
    pipe(
      db
        .query(
          `SELECT song FROM playlist_songs WHERE playlist_id = ?
           ORDER BY position LIMIT ?`,
        )
        .all(playlistId, limit),
      decodeRows(SongRow),
      Array.map(row => decodeStoredSong(row.song)),
      Array.getSomes,
    )

  const songIn = (playlistId: string, videoId: string): Option.Option<Song> =>
    pipe(
      db
        .query(
          'SELECT song FROM playlist_songs WHERE playlist_id = ? AND video_id = ?',
        )
        .all(playlistId, videoId),
      decodeRows(SongRow),
      Array.head,
      Option.flatMap(row => decodeSong(row.song)),
    )

  /** The song picked as the cover, while the playlist still holds it. */
  const coverSong = (row: SummaryRow): Option.Option<Song> =>
    pipe(
      Option.fromNullishOr(row.cover_video_id),
      Option.flatMap(videoId => songIn(row.id, videoId)),
      Option.filter(song => Array.isReadonlyArrayNonEmpty(song.artwork)),
    )

  const toSummary = (row: SummaryRow): MyPlaylistSummary => {
    const maybeCover = coverSong(row)
    return {
      id: row.id,
      title: row.title,
      isLiked: row.id === LIKED_PLAYLIST_ID,
      songCount: row.song_count,
      totalSeconds: Math.round(row.total_seconds),
      covers: Option.match(maybeCover, {
        onNone: () => mosaicCovers(songsOf(row.id, COVER_SEARCH_DEPTH)),
        onSome: song => [song.artwork],
      }),
      updatedAt: row.updated_at,
      createdAt: row.created_at,
      maybePlayedAt: Option.fromNullishOr(row.played_at),
      maybeDescription: Option.fromNullishOr(row.description),
      maybeCoverVideoId: Option.map(maybeCover, ({ videoId }) => videoId),
    }
  }

  const SUMMARY_SELECT = `
    SELECT p.id, p.title, p.description, p.cover_video_id,
      p.created_at, p.updated_at,
      (SELECT MAX(h.played_at) FROM playlist_songs played
        JOIN play_history h ON h.video_id = played.video_id
        WHERE played.playlist_id = p.id) AS played_at,
      COUNT(s.video_id) AS song_count,
      COALESCE(SUM(s.duration_seconds), 0) AS total_seconds
    FROM playlists p
    LEFT JOIN playlist_songs s ON s.playlist_id = p.id`

  const readSummary = (playlistId: string): Option.Option<MyPlaylistSummary> =>
    pipe(
      db
        .query(`${SUMMARY_SELECT} WHERE p.id = ? GROUP BY p.id`)
        .all(playlistId),
      decodeRows(SummaryRow),
      Array.head,
      Option.map(toSummary),
    )

  const readAlbums = (): ReadonlyArray<AlbumSummary> =>
    pipe(
      db
        .query(
          'SELECT album FROM saved_albums ORDER BY saved_at DESC, rowid DESC',
        )
        .all(),
      decodeRows(AlbumRow),
      Array.map(row => decodeAlbum(row.album)),
      Array.getSomes,
    )

  const readArtists = (): ReadonlyArray<ArtistSummary> =>
    pipe(
      db
        .query(
          `SELECT artist FROM followed_artists
           ORDER BY followed_at DESC, rowid DESC`,
        )
        .all(),
      decodeRows(ArtistRow),
      Array.map(row => decodeArtist(row.artist)),
      Array.getSomes,
    )

  /** Where each song played lately came from: its album and its artists. */
  const readPlays = () =>
    pipe(
      db
        .query(
          'SELECT song, played_at FROM play_history ORDER BY played_at DESC',
        )
        .all(),
      decodeRows(PlayedAtRow),
      Array.map(row =>
        Option.map(decodeSong(row.song), song => ({ song, at: row.played_at })),
      ),
      Array.getSomes,
    )

  const readLibrary = (): MyLibrary => {
    const plays = readPlays()
    return {
      playlists: pipe(
        db
          .query(
            `${SUMMARY_SELECT} GROUP BY p.id
           ORDER BY p.id = ? DESC, p.updated_at DESC, p.created_at DESC`,
          )
          .all(LIKED_PLAYLIST_ID),
        decodeRows(SummaryRow),
        Array.map(toSummary),
      ),
      likedVideoIds: pipe(
        db
          .query(
            `SELECT video_id FROM playlist_songs WHERE playlist_id = ?
           ORDER BY position`,
          )
          .all(LIKED_PLAYLIST_ID),
        decodeRows(VideoIdRow),
        Array.map(row => row.video_id),
      ),
      albums: readAlbums(),
      artists: readArtists(),
      albumPlayedAt: latestPlays(
        Array.map(plays, ({ song, at }) => ({
          ids: Option.match(song.maybeAlbum, {
            onNone: () => [],
            onSome: ({ id }) => [id],
          }),
          at,
        })),
      ),
      artistPlayedAt: latestPlays(
        Array.map(plays, ({ song, at }) => ({
          ids: Array.getSomes(
            Array.map(song.artists, ({ maybeId }) => maybeId),
          ),
          at,
        })),
      ),
    }
  }

  /**
   * Each song once, with when it first went into any playlist. SQLite takes
   * a bare column from the row MIN picked, so `song` is that copy. Two
   * videos of one song, such as a like kept from before the app swapped
   * music videos for songs, list once too, as the one added last.
   */
  const readLibrarySongs = (): ReadonlyArray<LibrarySong> =>
    pipe(
      db
        .query(
          `SELECT song, MIN(added_at) AS added_at FROM playlist_songs
           GROUP BY video_id
           ORDER BY added_at DESC, MIN(rowid)`,
        )
        .all(),
      decodeRows(AddedSongRow),
      Array.map(row =>
        Option.map(decodeStoredSong(row.song), song => ({
          song,
          addedAt: row.added_at,
        })),
      ),
      Array.getSomes,
      Array.dedupeWith(
        (left, right) => sameSongKey(left.song) === sameSongKey(right.song),
      ),
    )

  const readDetails = (playlistId: string): Option.Option<MyPlaylistDetails> =>
    Option.map(readSummary(playlistId), playlist => ({
      playlist,
      songs: songsOf(playlistId),
    }))

  const touch = (playlistId: string): void => {
    db.query('UPDATE playlists SET updated_at = ? WHERE id = ?').run(
      options.now(),
      playlistId,
    )
  }

  const edgePosition = (playlistId: string, edge: 'MIN' | 'MAX'): number =>
    pipe(
      db
        .query(
          `SELECT ${edge}(position) AS position FROM playlist_songs
           WHERE playlist_id = ?`,
        )
        .all(playlistId),
      decodeRows(PositionRow),
      Array.head,
      Option.flatMap(row => Option.fromNullishOr(row.position)),
      Option.getOrElse(() => 0),
    )

  /** Adds songs at one end, skipping any the playlist already holds. */
  const insertSongs = (
    playlistId: string,
    songs: ReadonlyArray<Song>,
    end: 'Start' | 'End',
  ): void => {
    const insert = db.query(
      `INSERT OR IGNORE INTO playlist_songs
         (playlist_id, video_id, position, duration_seconds, song, added_at)
       VALUES (?, ?, ?, ?, ?, ?)`,
    )
    const now = options.now()
    const unique = Array.dedupeWith(
      songs,
      (left, right) => left.videoId === right.videoId,
    )
    const ordered = end === 'Start' ? Array.reverse(unique) : unique
    Array.forEach(ordered, song => {
      const position =
        end === 'Start'
          ? edgePosition(playlistId, 'MIN') - 1
          : edgePosition(playlistId, 'MAX') + 1
      insert.run(
        playlistId,
        song.videoId,
        position,
        Option.getOrNull(song.maybeDurationSeconds),
        encodeSong(song),
        now,
      )
    })
  }

  const exists = (playlistId: string): boolean =>
    Option.isSome(readSummary(playlistId))

  const notFound = (playlistId: string) =>
    new MusicNotFoundError({ id: playlistId })

  const whenExists =
    (playlistId: string, change: () => void) =>
    (): Result.Result<Option.Option<string>, MusicNotFoundError> => {
      if (!exists(playlistId)) {
        return Result.fail(notFound(playlistId))
      }
      change()
      return Result.succeed(Option.some(playlistId))
    }

  const removeSong = (playlistId: string, videoId: string): void => {
    db.query(
      'DELETE FROM playlist_songs WHERE playlist_id = ? AND video_id = ?',
    ).run(playlistId, videoId)
    db.query(
      'UPDATE playlists SET cover_video_id = NULL WHERE id = ? AND cover_video_id = ?',
    ).run(playlistId, videoId)
  }

  const videoIdsOf = (playlistId: string): ReadonlyArray<string> =>
    pipe(
      db
        .query(
          `SELECT video_id FROM playlist_songs WHERE playlist_id = ?
           ORDER BY position`,
        )
        .all(playlistId),
      decodeRows(VideoIdRow),
      Array.map(row => row.video_id),
    )

  /**
   * Puts the song before another, or last when that one is not in the
   * playlist, and numbers every song again in its new order.
   */
  const moveSong = (
    playlistId: string,
    videoId: string,
    maybeBeforeVideoId: Option.Option<string>,
  ): void => {
    const videoIds = videoIdsOf(playlistId)
    if (!Array.contains(videoIds, videoId)) {
      return
    }
    const others = Array.filter(videoIds, id => id !== videoId)
    const at = pipe(
      maybeBeforeVideoId,
      Option.flatMap(beforeId =>
        Array.findFirstIndex(others, id => id === beforeId),
      ),
      Option.getOrElse(() => others.length),
    )
    const reordered = [
      ...Array.take(others, at),
      videoId,
      ...Array.drop(others, at),
    ]
    const setPosition = db.query(
      'UPDATE playlist_songs SET position = ? WHERE playlist_id = ? AND video_id = ?',
    )
    Array.forEach(reordered, (id, position) =>
      setPosition.run(position, playlistId, id),
    )
  }

  /** Changes one of my own playlists; Liked songs keeps its own. */
  const whenMine = (playlistId: string, change: () => void) =>
    whenExists(playlistId, () => {
      if (playlistId !== LIKED_PLAYLIST_ID) {
        change()
        touch(playlistId)
      }
    })

  /** Saving again moves the album to the top, with its latest details. */
  const setAlbumSaved = (album: AlbumSummary, isSaved: boolean): void => {
    if (isSaved) {
      db.query(
        `INSERT INTO saved_albums (album_id, album, saved_at) VALUES (?, ?, ?)
         ON CONFLICT (album_id) DO UPDATE SET
           album = excluded.album,
           saved_at = excluded.saved_at`,
      ).run(album.id, encodeAlbum(album), options.now())
    } else {
      db.query('DELETE FROM saved_albums WHERE album_id = ?').run(album.id)
    }
  }

  const setArtistFollowed = (
    artist: ArtistSummary,
    isFollowed: boolean,
  ): void => {
    if (isFollowed) {
      db.query(
        `INSERT INTO followed_artists (artist_id, artist, followed_at)
         VALUES (?, ?, ?)
         ON CONFLICT (artist_id) DO UPDATE SET
           artist = excluded.artist,
           followed_at = excluded.followed_at`,
      ).run(artist.id, encodeArtist(artist), options.now())
    } else {
      db.query('DELETE FROM followed_artists WHERE artist_id = ?').run(
        artist.id,
      )
    }
  }

  /**
   * Changes the database, returning the id of the playlist it changed, if
   * it changed one.
   */
  const change = (
    edit: PlaylistEdit,
  ): (() => Result.Result<Option.Option<string>, MusicNotFoundError>) =>
    Match.valueTags(edit, {
      Create:
        ({ title, songs }) =>
        () => {
          const id = options.newId()
          const now = options.now()
          db.query(
            `INSERT INTO playlists (id, title, created_at, updated_at)
             VALUES (?, ?, ?, ?)`,
          ).run(id, normalizeTitle(title), now, now)
          insertSongs(id, songs, 'End')
          return Result.succeed(Option.some(id))
        },
      Rename: ({ playlistId, title }) =>
        whenExists(playlistId, () => {
          if (playlistId !== LIKED_PLAYLIST_ID) {
            db.query('UPDATE playlists SET title = ? WHERE id = ?').run(
              normalizeTitle(title),
              playlistId,
            )
            touch(playlistId)
          }
        }),
      Delete: ({ playlistId }) =>
        whenExists(playlistId, () => {
          if (playlistId !== LIKED_PLAYLIST_ID) {
            db.query('DELETE FROM playlists WHERE id = ?').run(playlistId)
          }
        }),
      AddSongs: ({ playlistId, songs }) =>
        whenExists(playlistId, () => {
          insertSongs(playlistId, songs, 'End')
          touch(playlistId)
        }),
      RemoveSong: ({ playlistId, videoId }) =>
        whenExists(playlistId, () => {
          removeSong(playlistId, videoId)
          touch(playlistId)
        }),
      MoveSong: ({ playlistId, videoId, maybeBeforeVideoId }) =>
        whenMine(playlistId, () =>
          moveSong(playlistId, videoId, maybeBeforeVideoId),
        ),
      SetDescription: ({ playlistId, description }) =>
        whenMine(playlistId, () => {
          db.query('UPDATE playlists SET description = ? WHERE id = ?').run(
            Option.getOrNull(normalizeDescription(description)),
            playlistId,
          )
        }),
      SetCover: ({ playlistId, maybeVideoId }) =>
        whenMine(playlistId, () => {
          const isHeld = Option.match(maybeVideoId, {
            onNone: () => true,
            onSome: videoId => Option.isSome(songIn(playlistId, videoId)),
          })
          if (isHeld) {
            db.query(
              'UPDATE playlists SET cover_video_id = ? WHERE id = ?',
            ).run(Option.getOrNull(maybeVideoId), playlistId)
          }
        }),
      SetLiked:
        ({ song, isLiked }) =>
        () => {
          ensureLiked()
          if (isLiked) {
            insertSongs(LIKED_PLAYLIST_ID, [song], 'Start')
          } else {
            removeSong(LIKED_PLAYLIST_ID, song.videoId)
          }
          touch(LIKED_PLAYLIST_ID)
          return Result.succeed(Option.some(LIKED_PLAYLIST_ID))
        },
      SetAlbumSaved:
        ({ album, isSaved }) =>
        () => {
          setAlbumSaved(album, isSaved)
          return Result.succeed(Option.none())
        },
      SetArtistFollowed:
        ({ artist, isFollowed }) =>
        () => {
          setArtistFollowed(artist, isFollowed)
          return Result.succeed(Option.none())
        },
    })

  /** The songs an edit would add that the playlist already holds. */
  const alreadyHeld = (edit: PlaylistEdit): ReadonlyArray<string> =>
    edit._tag === 'AddSongs'
      ? pipe(
          edit.songs,
          Array.map(({ videoId }) => videoId),
          Array.dedupe,
          Array.intersection(videoIdsOf(edit.playlistId)),
        )
      : []

  /** Runs the change in one transaction, then reads back what it changed. */
  const applyEdit = (
    edit: PlaylistEdit,
  ): Result.Result<PlaylistEditResult, MusicNotFoundError> =>
    db.transaction(() => {
      const alreadyHeldVideoIds = alreadyHeld(edit)
      return Result.map(change(edit)(), maybeChangedId => ({
        library: readLibrary(),
        maybePlaylist: Option.flatMap(maybeChangedId, readDetails),
        alreadyHeldVideoIds,
      }))
    })()

  /** Moves the song to the top of the history and drops the oldest plays. */
  const writePlay = (song: Song): void => {
    db.transaction(() => {
      db.query(
        `INSERT INTO play_history (video_id, song, played_at, play_count)
         VALUES (?, ?, ?, 1)
         ON CONFLICT (video_id) DO UPDATE SET
           song = excluded.song,
           played_at = excluded.played_at,
           play_count = play_count + 1`,
      ).run(song.videoId, encodeSong(song), options.now())
      db.query(
        `DELETE FROM play_history WHERE video_id NOT IN (
           SELECT video_id FROM play_history
           ORDER BY played_at DESC LIMIT ?
         )`,
      ).run(PLAY_HISTORY_SIZE)
    })()
  }

  const readRecentlyPlayed = (limit: number): ReadonlyArray<Song> =>
    pipe(
      db
        .query(
          `SELECT song FROM play_history
           ORDER BY played_at DESC LIMIT ?`,
        )
        .all(limit),
      decodeRows(SongRow),
      Array.map(row => decodeStoredSong(row.song)),
      Array.getSomes,
    )

  const readMostPlayed = (limit: number): ReadonlyArray<PlayedSong> =>
    pipe(
      db
        .query(
          `SELECT song, play_count FROM play_history
           ORDER BY play_count DESC, played_at DESC LIMIT ?`,
        )
        .all(limit),
      decodeRows(PlayedRow),
      Array.map(row =>
        Option.map(decodeStoredSong(row.song), song => ({
          song,
          playCount: row.play_count,
        })),
      ),
      Array.getSomes,
    )

  const readHistoryVideos = (): ReadonlyArray<Song> =>
    pipe(
      db
        .query(
          'SELECT video_id, song FROM play_history ORDER BY played_at DESC',
        )
        .all(),
      decodeRows(HistoryRow),
      Array.map(row =>
        Option.filter(
          decodeStoredSong(row.song),
          song => song.videoId === row.video_id && isVideoCover(song),
        ),
      ),
      Array.getSomes,
    )

  const writeInHistory = (videoId: string, song: Song): void => {
    db.transaction(() => {
      if (song.videoId === videoId) {
        db.query('UPDATE play_history SET song = ? WHERE video_id = ?').run(
          encodeSong(song),
          videoId,
        )
        return
      }
      db.query(
        `INSERT INTO play_history (video_id, song, played_at, play_count)
         SELECT ?, ?, played_at, play_count FROM play_history
         WHERE video_id = ?
         ON CONFLICT (video_id) DO UPDATE SET
           song = excluded.song,
           played_at = MAX(played_at, excluded.played_at),
           play_count = play_count + excluded.play_count`,
      ).run(song.videoId, encodeSong(song), videoId)
      db.query('DELETE FROM play_history WHERE video_id = ?').run(videoId)
    })()
  }

  const readKeptAlbumIds = (): ReadonlyArray<string> =>
    pipe(
      db
        .query(
          'SELECT song FROM playlist_songs UNION ALL SELECT song FROM play_history',
        )
        .all(),
      decodeRows(SongRow),
      Array.flatMap(row =>
        Option.toArray(
          Option.flatMap(decodeStoredSong(row.song), song =>
            Option.map(song.maybeAlbum, ({ id }) => id),
          ),
        ),
      ),
      Array.dedupe,
    )

  const writeVideoReplacements = (songs: ReadonlyMap<string, Song>): number =>
    db.transaction(() => {
      const placesOf = db.query(
        'SELECT playlist_id AS id FROM playlist_songs WHERE video_id = ?',
      )
      const hasSong = db.query(
        'SELECT 1 FROM playlist_songs WHERE playlist_id = ? AND video_id = ?',
      )
      const remove = db.query(
        'DELETE FROM playlist_songs WHERE playlist_id = ? AND video_id = ?',
      )
      const replace = db.query(
        `UPDATE playlist_songs SET video_id = ?, song = ?,
           duration_seconds = COALESCE(?, duration_seconds)
         WHERE playlist_id = ? AND video_id = ?`,
      )
      const replaceCover = db.query(
        'UPDATE playlists SET cover_video_id = ? WHERE cover_video_id = ?',
      )
      const isPlayed = db.query('SELECT 1 FROM play_history WHERE video_id = ?')
      let changed = 0
      for (const [videoId, song] of songs) {
        if (song.videoId === videoId) continue
        const playlistIds = decodeRows(IdRow)(placesOf.all(videoId))
        for (const { id } of playlistIds) {
          if (hasSong.get(id, song.videoId) === null) {
            replace.run(
              song.videoId,
              encodeSong(song),
              Option.getOrNull(song.maybeDurationSeconds),
              id,
              videoId,
            )
          } else {
            remove.run(id, videoId)
          }
          changed += 1
        }
        replaceCover.run(song.videoId, videoId)
        if (isPlayed.get(videoId) !== null) {
          writeInHistory(videoId, song)
          changed += 1
        }
      }
      return changed
    })()

  const readHasRepaired = (name: string): boolean =>
    db.query('SELECT 1 FROM repairs WHERE name = ?').get(name) !== null

  const writeRepaired = (name: string): void => {
    db.query(
      'INSERT OR REPLACE INTO repairs (name, done_at) VALUES (?, ?)',
    ).run(name, options.now())
  }

  const attempt = <A>(run: () => A) =>
    Effect.try({
      try: run,
      catch: cause => new PlaylistStoreError({ message: errorMessage(cause) }),
    })

  return {
    library: Effect.fn('PlaylistStore.library')(function* () {
      return yield* attempt(readLibrary)
    }),
    librarySongs: Effect.fn('PlaylistStore.librarySongs')(function* () {
      return yield* attempt(readLibrarySongs)
    }),
    playlist: Effect.fn('PlaylistStore.playlist')(function* (
      playlistId: string,
    ) {
      const maybeDetails = yield* attempt(() => readDetails(playlistId))
      return yield* Option.match(maybeDetails, {
        onNone: () => Effect.fail(notFound(playlistId)),
        onSome: Effect.succeed,
      })
    }),
    edit: Effect.fn('PlaylistStore.edit')(function* (edit: PlaylistEdit) {
      const result = yield* attempt(() => applyEdit(edit))
      return yield* Effect.fromResult(result)
    }),
    recordPlay: Effect.fn('PlaylistStore.recordPlay')(function* (song: Song) {
      yield* attempt(() => writePlay(song))
    }),
    recentlyPlayed: Effect.fn('PlaylistStore.recentlyPlayed')(function* (
      limit: number,
    ) {
      return yield* attempt(() => readRecentlyPlayed(limit))
    }),
    mostPlayed: Effect.fn('PlaylistStore.mostPlayed')(function* (
      limit: number,
    ) {
      return yield* attempt(() => readMostPlayed(limit))
    }),
    historyVideos: Effect.fn('PlaylistStore.historyVideos')(function* () {
      return yield* attempt(readHistoryVideos)
    }),
    replaceInHistory: Effect.fn('PlaylistStore.replaceInHistory')(function* (
      videoId: string,
      song: Song,
    ) {
      yield* attempt(() => writeInHistory(videoId, song))
    }),
    keptAlbumIds: Effect.fn('PlaylistStore.keptAlbumIds')(function* () {
      return yield* attempt(readKeptAlbumIds)
    }),
    replaceVideos: Effect.fn('PlaylistStore.replaceVideos')(function* (
      songs: ReadonlyMap<string, Song>,
    ) {
      return yield* attempt(() => writeVideoReplacements(songs))
    }),
    hasRepaired: Effect.fn('PlaylistStore.hasRepaired')(function* (
      name: string,
    ) {
      return yield* attempt(() => readHasRepaired(name))
    }),
    markRepaired: Effect.fn('PlaylistStore.markRepaired')(function* (
      name: string,
    ) {
      yield* attempt(() => writeRepaired(name))
    }),
  }
}

/**
 * Opens the playlist database at `PLAYLISTS_DB_PATH`, by default
 * `~/.local/share/music/playlists.sqlite`, for the life of the server.
 */
export const PlaylistStoreLive = Layer.effect(PlaylistStore)(
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const file = yield* Config.String('PLAYLISTS_DB_PATH').pipe(
      Config.withDefault(
        path.join(home, '.local', 'share', 'music', 'playlists.sqlite'),
      ),
    )
    yield* fs
      .makeDirectory(path.dirname(file), { recursive: true })
      .pipe(Effect.orDie)
    const db = yield* Effect.acquireRelease(
      Effect.sync(() => new Database(file, { create: true, strict: true })),
      database => Effect.sync(() => database.close()),
    )
    return PlaylistStore.of(
      makePlaylistStore(db, {
        now: () => Date.now(),
        newId: () => crypto.randomUUID(),
      }),
    )
  }),
)
