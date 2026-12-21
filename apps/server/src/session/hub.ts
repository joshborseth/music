import {
  Config,
  Context,
  Duration,
  Effect,
  Exit,
  FiberMap,
  FileSystem,
  Layer,
  Match,
  Option,
  Path,
  Queue,
  Schedule,
  Schema,
  Scope,
  Semaphore,
  Stream,
  SubscriptionRef,
} from 'effect'
import { HttpRouter, HttpServerRequest, HttpServerResponse } from 'effect/http'
import type { ChildProcessSpawner } from 'effect/process'
import type { Socket } from 'effect/socket'

import { Session } from '@music/shared'

import { HOME_OWNER, ownerOf } from '../access/owner.ts'
import { AudioStore } from '../audioStore.ts'
import { TimedLyrics } from '../lyrics/service.ts'
import { Libraries } from '../playlists/libraries.ts'
import type { PlaylistStoreShape } from '../playlists/store.ts'
import { Prefetcher } from '../prefetch.ts'
import { songFromQueueTrack, toQueueTrack } from '../tvCatalog/mapping.ts'
import { type MusicVideo } from '../youtubeMusic/mapping.ts'
import { YouTubeMusic } from '../youtubeMusic/service.ts'
import { type Listening, hear } from './listening.ts'
import {
  type Model,
  type Outcome,
  type SessionMessage,
  appendAutoplay,
  fillDuration,
  initialModel,
  lookahead,
  missingDurations,
  playerLost,
  quietSinceAfter,
  refresh,
  sleepTimerRang,
  toSessionState,
  unchanged,
  update,
  updateAll,
  wakeTimedOut,
} from './model.ts'
import {
  isByVideoArtist,
  queuedVideos,
  withCleanTitles,
  withSongsForVideos,
} from './oldVideos.ts'
import {
  SavedSessionJson,
  fromSaved,
  nextEntryNumber,
  toSaved,
} from './saved.ts'
import { readUtcOffsetMinutes } from './utcOffset.ts'
import { TvWaker, keepWaking } from './wake.ts'

/*
 * One shared playback session for every device. Each WebSocket sends `Hello`
 * first, then commands and (if it is the player) progress. Every change is
 * sent to every connection as a full `State`. Transitions are serialized by
 * one lock so all devices see the same order.
 */

/** Changes this close together are written to disk once. */
const SAVE_AFTER = '1 second'
/** How long the player may drop off (Wi-Fi blip, app restart) before pausing. */
const PLAYER_GRACE = '15 seconds'
/** How long a woken TV gets to open the app and connect. */
const WAKE_TIMEOUT = '90 seconds'
/** What every phone is told when the TV can't be woken from here. */
const TV_OUT_OF_REACH =
  'The TV is asleep and off the network. Turn it on with its remote, and the music starts there.'
/** Only the latest state matters to a slow client. */
const MAILBOX_SIZE = 32
/** Timed lyrics are looked up for the current song and the one after it. */
const LYRICS_AHEAD = 2
const MAX_WARMED_LYRICS = 500
/** Song lengths remembered before the memory starts over. */
const KNOWN_DURATIONS_CAPACITY = 2000
/** How often to ask Home Assistant whether the TV is on, while a phone looks. */
const POWER_POLL_INTERVAL = '20 seconds'
/** How often to read the house's UTC offset, to catch a clock change. */
const UTC_OFFSET_INTERVAL = '1 minute'
/** How long a play waits for the song's album and artist links before keeping the queue's copy. */
const HISTORY_LOOKUP_TIMEOUT = '5 seconds'
/** Device names remembered, to show a player that went away. */
const KNOWN_DEVICES_CAPACITY = 200
/** Music videos saved before #73 looked up at once at start. */
const OLD_VIDEO_LOOKUPS = 4

/** The one-time repair of songs saved as an album page's music videos. */
const ALBUM_VIDEOS_REPAIR = 'album-videos'

/** Who changes the session through `control` when there is no TV. */
const AGENT_DEVICE_ID = 'agent'

/** A volume from a client, kept between 0 and 1. */
const clampVolume = (level: number): number =>
  Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0

interface Connection {
  readonly deviceId: string
  readonly name: string
  readonly kind: Session.DeviceKind
  readonly mailbox: Queue.Queue<string>
  /** How many of this connection's messages the session has taken in. */
  readonly acked: () => number
}

export class SessionHub extends Context.Service<
  SessionHub,
  {
    /** Serve one device's socket, in the session of `owner` (`access/owner.ts`). */
    readonly handle: (
      socket: Socket.Socket,
      owner: string,
    ) => Effect.Effect<void, never, Scope.Scope>
    /** The owner's session (the TV's) as every device last saw it, then each change. */
    readonly states: Stream.Stream<Session.SessionState>
    /**
     * When the music last stopped (epoch ms) in every session, or `null`
     * while it plays in any. A deploy waits for this to restart the server.
     */
    readonly quietSince: Effect.Effect<number | null>
    /**
     * Change the owner's session for someone without a device in it (an
     * agent, `agent/tools.ts`): every message in one step, so no device
     * sees half of it. They count as the TV's own, so music that nothing
     * plays yet goes to the TV, and never to the one asking.
     */
    readonly control: (
      messages: ReadonlyArray<SessionMessage>,
    ) => Effect.Effect<void>
    /** The owner's session now, and what its player last reported. */
    readonly playback: Effect.Effect<Playback>
    /**
     * Ask a device in the owner's session to change its own volume (0 to 1),
     * as a phone's volume slider does. False when it has no connection to
     * ask. The device answers with `Volume`, which `playback` then shows.
     */
    readonly setVolume: (
      deviceId: string,
      level: number,
    ) => Effect.Effect<boolean>
    /** Drop an account's session and its saved file, once the account is gone. */
    readonly forget: (owner: string) => Effect.Effect<void>
  }
>()('music/SessionHub') {}

/** A player's latest position report. */
export interface PlayerProgress {
  readonly deviceId: string
  readonly entryId: string
  readonly positionSeconds: number
  /** When it came (epoch ms). */
  readonly at: number
}

export interface Playback {
  readonly state: Session.SessionState
  readonly maybeProgress: Option.Option<PlayerProgress>
  /** Devices being woken that turned out to be off the network. */
  readonly unreachable: ReadonlyArray<string>
}

/** One person's session: their queue, their devices, their playback. */
interface Room {
  readonly handle: (
    socket: Socket.Socket,
  ) => Effect.Effect<void, never, Scope.Scope>
  readonly states: Stream.Stream<Session.SessionState>
  readonly quietSince: Effect.Effect<number | null>
  readonly control: (
    messages: ReadonlyArray<SessionMessage>,
  ) => Effect.Effect<void>
  readonly playback: Effect.Effect<Playback>
  readonly setVolume: (
    deviceId: string,
    level: number,
  ) => Effect.Effect<boolean>
}

interface RoomSettings {
  /** `home` for the owner's session, or an account's id. */
  readonly owner: string
  readonly savedFile: string
  readonly playlistStore: PlaylistStoreShape
  /** The TVs Home Assistant can wake: only the owner's session has any. */
  readonly waker: TvWaker['Service']
}

/** A waker for a session without TVs to wake. */
const noWaker: TvWaker['Service'] = {
  devices: [],
  wake: () => Effect.void,
  isPoweredOn: () => Effect.succeed(Option.none()),
}

const encodeServerMessage = Schema.encodeSync(Session.ServerMessageJson)
const decodeClientMessage = Schema.decodeUnknownOption(
  Session.ClientMessageJson,
)
const textDecoder = new TextDecoder()

const makeRoom = (settings: RoomSettings) =>
  Effect.gen(function* () {
    const { waker, playlistStore, savedFile, owner } = settings
    const audioStore = yield* AudioStore
    const prefetcher = yield* Prefetcher
    const youTubeMusic = yield* YouTubeMusic
    const timedLyrics = yield* TimedLyrics
    const lock = yield* Semaphore.make(1)
    const timers = yield* FiberMap.make<string>()
    const hubScope = yield* Scope.Scope
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path

    // Start from the session saved before the last restart, if any.
    let model: Model = yield* fs.readFileString(savedFile).pipe(
      Effect.flatMap(Schema.decodeUnknownEffect(SavedSessionJson)),
      Effect.map(saved => withCleanTitles(fromSaved(saved, Date.now()))),
      Effect.tap(restored =>
        Effect.logInfo(
          `Restored the session: ${restored.queue.length} songs in the queue`,
        ),
      ),
      Effect.catchTag('PlatformError', () => Effect.succeed(initialModel)),
      Effect.catch(error =>
        Effect.as(
          Effect.logWarning('The saved session could not be read', error),
          initialModel,
        ),
      ),
    )
    const latestState = yield* SubscriptionRef.make(toSessionState(model, []))
    let quietSince = quietSinceAfter(null, model, Date.now())

    /** Write the session now, replacing the file in one step. */
    const save = Effect.gen(function* () {
      const text = yield* Schema.encodeEffect(SavedSessionJson)(
        toSaved(model, Date.now()),
      )
      const partial = `${savedFile}.partial`
      yield* fs.makeDirectory(path.dirname(savedFile), { recursive: true })
      yield* fs.writeFileString(partial, text)
      yield* fs.rename(partial, savedFile)
    }).pipe(
      Effect.catch(error =>
        Effect.logWarning('The session could not be saved', error),
      ),
    )
    yield* Effect.addFinalizer(() => save)
    const connections = new Map<number, Connection>()
    /** Each connection's own volume, as its device last reported it. */
    const volumes = new Map<number, number | null>()
    /** Every device seen, so a player that went offline keeps its name. */
    const knownDevices = new Map<
      string,
      { readonly name: string; readonly kind: Session.DeviceKind }
    >()
    /** Whether each TV is on, as Home Assistant last said. */
    const poweredOn = new Map<string, boolean>()
    /** Devices being woken that are off the network. */
    const unreachable = new Set<string>()
    let maybeProgress = Option.none<PlayerProgress>()
    let utcOffsetMinutes = yield* readUtcOffsetMinutes
    let nextConnectionId = 0
    let nextEntryId = nextEntryNumber(model.queue)

    const isOnline = (deviceId: string) => {
      for (const connection of connections.values()) {
        if (connection.deviceId === deviceId) return true
      }
      return false
    }

    const isWakeable = (deviceId: string) =>
      waker.devices.some(device => device.id === deviceId)

    const devices = (): ReadonlyArray<Session.Device> => {
      const byId = new Map<string, Session.Device>()
      for (const [connectionId, connection] of connections) {
        byId.set(connection.deviceId, {
          id: connection.deviceId,
          name: connection.name,
          kind: connection.kind,
          online: true,
          waking: false,
          poweredOn: poweredOn.get(connection.deviceId) ?? null,
          volume: volumes.get(connectionId) ?? null,
        })
      }
      for (const device of waker.devices) {
        if (!byId.has(device.id)) {
          byId.set(device.id, {
            id: device.id,
            name: device.name,
            kind: 'Tv',
            online: false,
            waking: model.waking.includes(device.id),
            poweredOn: poweredOn.get(device.id) ?? null,
            volume: null,
          })
        }
      }
      // NOTE: the player stays listed while it is away (a locked phone, a
      // closed TV app), so every device can say where the session is.
      const maybeAway = Option.flatMap(
        Option.fromNullishOr(model.activeDeviceId),
        id =>
          byId.has(id)
            ? Option.none()
            : Option.map(Option.fromNullishOr(knownDevices.get(id)), known => ({
                id,
                ...known,
              })),
      )
      if (Option.isSome(maybeAway)) {
        const away = maybeAway.value
        byId.set(away.id, {
          id: away.id,
          name: away.name,
          kind: away.kind,
          online: false,
          waking: model.waking.includes(away.id),
          poweredOn: null,
          volume: null,
        })
      }
      return [...byId.values()]
    }

    const sendAll = (text: string) =>
      Effect.forEach(
        connections.values(),
        connection => Queue.offer(connection.mailbox, text),
        { discard: true },
      )

    const stateFor = (
      connection: Connection,
      state: Session.SessionState,
      serverNow: number,
    ) =>
      Queue.offer(
        connection.mailbox,
        encodeServerMessage({
          _tag: 'State',
          state,
          serverNow,
          utcOffsetMinutes,
          ack: connection.acked(),
        }),
      )

    const broadcastState = Effect.suspend(() => {
      const state = toSessionState(model, devices())
      const serverNow = Date.now()
      return Effect.andThen(
        SubscriptionRef.set(latestState, state),
        Effect.forEach(
          connections.values(),
          connection => stateFor(connection, state, serverNow),
          { discard: true },
        ),
      )
    })

    /** Pass a volume change on to every connection of that device. */
    const forwardVolume = (deviceId: string, level: number) =>
      Effect.forEach(
        connections.values(),
        connection =>
          connection.deviceId === deviceId
            ? Queue.offer(
                connection.mailbox,
                encodeServerMessage({
                  _tag: 'SetVolume',
                  level: clampVolume(level),
                }),
              )
            : Effect.void,
        { discard: true },
      )

    /** The state as it is, for one connection waiting on its `ack`. */
    const replyState = (connection: Connection) =>
      Effect.suspend(() =>
        stateFor(connection, toSessionState(model, devices()), Date.now()),
      )

    let maybeAutoplayAfter = Option.none<string>()

    /**
     * Adds a song to the play history that Home's "Recently played" and
     * "Jump back in" show, with its album and artist links when YouTube
     * Music answers in time. Off the lock, and never fails the session.
     */
    const rememberPlay = (track: Session.QueueTrack) =>
      youTubeMusic.getSong(track.videoId).pipe(
        Effect.map(details => details.song),
        Effect.timeout(HISTORY_LOOKUP_TIMEOUT),
        Effect.orElseSucceed(() => songFromQueueTrack(track)),
        Effect.flatMap(playlistStore.recordPlay),
        Effect.tapError(error =>
          Effect.logWarning('Could not remember a play', error.message),
        ),
        Effect.ignore,
        Effect.forkIn(hubScope),
        Effect.asVoid,
      )

    /**
     * How much the player has played of the current entry. A song counts as
     * played (`listening.ts`) once it has really played for 30 seconds, or
     * half of it when shorter, so skipping through a queue counts nothing.
     */
    let maybeListening = Option.none<Listening>()

    /**
     * Follow a `Progress` report from the player, under the lock, and give
     * the song when it has just become a play.
     */
    const listen = (
      current: Model,
      senderId: string,
      report: Session.ClientMessage,
    ): Option.Option<Session.QueueTrack> => {
      if (
        report._tag !== 'Progress' ||
        current.activeDeviceId !== senderId ||
        current.currentEntryId !== report.entryId
      ) {
        return Option.none()
      }
      const entry = current.queue.find(
        queued => queued.entryId === report.entryId,
      )
      if (entry === undefined) return Option.none()
      const heard = hear(maybeListening, {
        entryId: report.entryId,
        positionSeconds: report.positionSeconds,
        playing: report.playing,
        durationSeconds: entry.track.durationSeconds,
        at: Date.now(),
      })
      maybeListening = Option.some(heard.listening)
      return heard.isNewPlay ? Option.some(entry.track) : Option.none()
    }

    /** Count a song that has played: the history, and the cache's favorites. */
    const countPlay = (track: Session.QueueTrack) =>
      Effect.andThen(audioStore.markPlayed(track.videoId), rememberPlay(track))

    /**
     * As the queue runs out with autoplay on, add the songs YouTube Music
     * would play after its last one. They then get ready like any queued
     * song. Once per last song.
     */
    const extendWithAutoplay = (maybeAfter: Option.Option<string>) =>
      Effect.suspend(() => {
        if (Option.isNone(maybeAfter)) {
          maybeAutoplayAfter = Option.none()
          return Effect.void
        }
        const last = maybeAfter.value
        if (Option.contains(maybeAutoplayAfter, last)) return Effect.void
        maybeAutoplayAfter = Option.some(last)
        return youTubeMusic.getUpNext(last).pipe(
          Effect.flatMap(songs =>
            apply(current =>
              appendAutoplay(
                current,
                last,
                songs.map(toQueueTrack),
                makeEntryId,
              ),
            ),
          ),
          Effect.tapError(error =>
            Effect.logWarning('Autoplay found no songs', error),
          ),
          Effect.ignore,
          Effect.forkIn(hubScope),
          Effect.asVoid,
        )
      })

    /**
     * Song lengths looked up so far (`None`: YouTube gave none), and the
     * lookups still running, so each song is asked for once.
     */
    const knownDurations = new Map<string, Option.Option<number>>()
    const lookingUpDurations = new Set<string>()

    const lookUpDuration = (videoId: string) =>
      Effect.suspend(() => {
        const known = knownDurations.get(videoId)
        if (known !== undefined) return Effect.succeed(known)
        return youTubeMusic.getDurationSeconds(videoId).pipe(
          Effect.tap(maybeSeconds =>
            Effect.sync(() => {
              if (knownDurations.size >= KNOWN_DURATIONS_CAPACITY) {
                knownDurations.clear()
              }
              knownDurations.set(videoId, maybeSeconds)
            }),
          ),
        )
      })

    /**
     * Fill in the length of songs queued without one (Home's rows give none),
     * so players can show progress and seek. A failed lookup is tried again
     * with the next change.
     */
    const fillMissingDurations = (videoIds: ReadonlyArray<string>) =>
      Effect.forEach(
        missingDurations(model, videoIds).filter(
          videoId => !lookingUpDurations.has(videoId),
        ),
        videoId => {
          lookingUpDurations.add(videoId)
          return lookUpDuration(videoId).pipe(
            Effect.flatMap(
              Option.match({
                onNone: () => Effect.void,
                onSome: seconds =>
                  apply(current => fillDuration(current, videoId, seconds)),
              }),
            ),
            Effect.ensuring(
              Effect.sync(() => lookingUpDurations.delete(videoId)),
            ),
            Effect.ignore,
            Effect.forkIn(hubScope),
          )
        },
        { discard: true },
      )

    /** Songs whose timed lyrics were already looked up ahead of time. */
    const warmedLyrics = new Set<string>()

    /** Look up timed lyrics for the current and next songs before they show. */
    const warmLyrics = (videoIds: ReadonlyArray<string>) =>
      Effect.forEach(
        videoIds
          .slice(0, LYRICS_AHEAD)
          .filter(videoId => !warmedLyrics.has(videoId)),
        videoId => {
          if (warmedLyrics.size >= MAX_WARMED_LYRICS) warmedLyrics.clear()
          warmedLyrics.add(videoId)
          return youTubeMusic.getSong(videoId).pipe(
            Effect.flatMap(details => timedLyrics.warm(details.song)),
            Effect.ignore,
            Effect.forkIn(hubScope),
          )
        },
        { discard: true },
      )

    /**
     * Whether a TV may show the visuals soon: one is connected, or being
     * woken. Only then are the queue's montages and cover depths, which
     * only a TV shows, made ahead; a phone playing alone never asks for
     * them, and a TV that connects later asks for the song playing itself.
     */
    const tvWatching = () =>
      model.waking.length > 0 ||
      Array.from(connections.values()).some(
        connection => connection.kind === 'Tv',
      )

    /** Keep the current song and the next five ready, and look ahead further. */
    const prepareAhead = Effect.suspend(() => {
      const ahead = lookahead(model)
      const forTv = tvWatching()
      return Effect.all(
        [
          fillMissingDurations(ahead.download),
          warmLyrics(ahead.download),
          audioStore.protect(owner, ahead.download),
          prefetcher.plan(`Queue:${owner}`, [
            ...ahead.download.map((videoId, index) => ({
              videoId,
              kind: 'Download' as const,
              priority: index,
              artworkUrl: forTv
                ? (model.queue.find(entry => entry.track.videoId === videoId)
                    ?.track.artworkUrl ?? undefined)
                : undefined,
              montage: forTv,
            })),
            ...ahead.resolve.map((videoId, index) => ({
              videoId,
              kind: 'Resolve' as const,
              priority: 20 + index,
            })),
          ]),
          extendWithAutoplay(ahead.maybeAutoplayAfter),
        ],
        { discard: true },
      )
    })

    /** The moment the sleep timer's fiber waits for, if one waits. */
    let maybeSleepAt = Option.none<number>()

    /**
     * Keep one fiber waiting for the sleep timer's time, and none when no
     * timer is set or it waits for the song's end (the player says when a
     * song ends). It pauses the session from outside itself, because pausing
     * clears the timer, and clearing the timer removes this very fiber.
     */
    const syncSleepTimer = Effect.suspend(() => {
      const timer = model.sleepTimer
      if (timer === null || timer._tag !== 'At') {
        if (Option.isNone(maybeSleepAt)) return Effect.void
        maybeSleepAt = Option.none()
        return FiberMap.remove(timers, 'sleep')
      }
      if (Option.contains(maybeSleepAt, timer.endsAt)) return Effect.void
      maybeSleepAt = Option.some(timer.endsAt)
      return FiberMap.run(
        timers,
        'sleep',
        Effect.sleep(
          Duration.millis(Math.max(0, timer.endsAt - Date.now())),
        ).pipe(
          Effect.andThen(
            Effect.forkIn(
              apply(current => sleepTimerRang(current, Date.now())),
              hubScope,
            ),
          ),
        ),
      )
    })

    /**
     * Run one transition under the lock and carry out what it asks for. A
     * transition that changes nothing still answers `replyTo`, whose `ack`
     * then covers its message.
     */
    const apply = (
      transition: (model: Model) => Outcome,
      maybeReplyTo: Option.Option<Connection> = Option.none(),
    ): Effect.Effect<void> =>
      lock.withPermits(1)(
        Effect.gen(function* () {
          const outcome = transition(model)
          model = outcome.model
          quietSince = quietSinceAfter(quietSince, model, Date.now())
          if (outcome.broadcast) {
            yield* broadcastState
            yield* syncSleepTimer
            yield* prepareAhead
            yield* FiberMap.run(
              timers,
              'save',
              Effect.andThen(Effect.sleep(SAVE_AFTER), save),
            )
          } else if (Option.isSome(maybeReplyTo)) {
            yield* replyState(maybeReplyTo.value)
          }
          if (Option.isSome(outcome.maybeNotice)) {
            yield* sendAll(
              encodeServerMessage({
                _tag: 'Notice',
                message: outcome.maybeNotice.value,
              }),
            )
          }
          if (Option.isSome(outcome.maybeWake)) {
            yield* startWaking(outcome.maybeWake.value)
          }
        }),
      )

    /** Wake a device until it connects (its `Hello` ends this) or time is up. */
    const startWaking = (deviceId: string) =>
      Effect.suspend(() => {
        unreachable.delete(deviceId)
        return FiberMap.run(
          timers,
          `wake:${deviceId}`,
          keepWaking({
            wake: waker.wake(deviceId),
            isReachable: Effect.map(waker.isPoweredOn(deviceId), Option.isSome),
            onUnreachable: Effect.suspend(() => {
              unreachable.add(deviceId)
              return Effect.andThen(
                Effect.logWarning('The TV is off the network', { deviceId }),
                sendAll(
                  encodeServerMessage({
                    _tag: 'Notice',
                    message: TV_OUT_OF_REACH,
                  }),
                ),
              )
            }),
          }).pipe(
            Effect.timeoutOption(WAKE_TIMEOUT),
            Effect.catch(error =>
              Effect.logWarning('Waking the TV failed', error.message),
            ),
            Effect.andThen(
              Effect.suspend(() => {
                unreachable.delete(deviceId)
                return apply(current =>
                  wakeTimedOut(current, deviceId, Date.now()),
                )
              }),
            ),
          ),
        )
      })

    const makeEntryId = () => `e${(nextEntryId++).toString(36)}`

    // A timer saved before a restart still stops the music on time.
    yield* lock.withPermits(1)(syncSleepTimer)

    /** The song a music video is of, when it is by the video's artist. */
    const songForVideo = (video: MusicVideo) =>
      youTubeMusic
        .getSongForVideo(video)
        .pipe(Effect.map(Option.filter(song => isByVideoArtist(song, video))))

    /**
     * Music videos saved before the app played songs, not videos (#73): put
     * the song each is of in its place in the queue and the play history, so
     * the player and Home show its title and square cover. In the
     * background, since each takes a song search; the session changes once
     * the queue's are found.
     */
    const replaceOldVideos = Effect.gen(function* () {
      const videos = queuedVideos(model)
      const queueSongs = new Map<string, Session.QueueTrack>()
      yield* Effect.forEach(
        videos,
        video =>
          Effect.map(songForVideo(video), maybeSong => {
            if (Option.isSome(maybeSong)) {
              queueSongs.set(video.videoId, toQueueTrack(maybeSong.value))
            }
          }),
        { concurrency: OLD_VIDEO_LOOKUPS, discard: true },
      )
      if (queueSongs.size > 0) {
        yield* apply(current => withSongsForVideos(current, queueSongs))
      }
      const played = yield* playlistStore.historyVideos()
      const playedSongs = yield* Effect.forEach(
        played,
        video =>
          Effect.flatMap(
            songForVideo(video),
            Option.match({
              onNone: () => Effect.succeed(0),
              onSome: song =>
                Effect.as(
                  playlistStore.replaceInHistory(video.videoId, song),
                  1,
                ),
            }),
          ),
        { concurrency: OLD_VIDEO_LOOKUPS },
      )
      const replaced = playedSongs.reduce((sum, count) => sum + count, 0)
      if (videos.length > 0 || played.length > 0) {
        yield* Effect.logInfo(
          `Replaced old music videos with their songs: ${queueSongs.size} of ${videos.length} in the queue, ${replaced} of ${played.length} in the play history`,
        )
      }
    }).pipe(
      Effect.catch(error =>
        Effect.logWarning('Could not replace old music videos', error),
      ),
    )
    yield* Effect.forkIn(replaceOldVideos, hubScope)

    /**
     * Songs saved from an album page that listed music videos in their
     * place (Geese's "Getting Killed"), before `getAlbum` swapped them for
     * their songs: each album's videos become its songs in the playlists,
     * Liked songs, and the play history. Once per library, in the
     * background; a failed album leaves it to run again at the next start.
     */
    const replaceAlbumVideos = Effect.gen(function* () {
      if (yield* playlistStore.hasRepaired(ALBUM_VIDEOS_REPAIR)) return
      const albumIds = yield* playlistStore.keptAlbumIds()
      const results = yield* Effect.forEach(
        albumIds,
        albumId =>
          youTubeMusic.getAlbumSongsForVideos(albumId).pipe(
            Effect.flatMap(songs => playlistStore.replaceVideos(songs)),
            Effect.map(Option.some),
            Effect.catchTag('MusicNotFoundError', () =>
              Effect.succeed(Option.some(0)),
            ),
            Effect.catchTag('YouTubeMusicError', () =>
              Effect.succeed(Option.none<number>()),
            ),
          ),
        { concurrency: OLD_VIDEO_LOOKUPS },
      )
      const counts = results.flatMap(Option.toArray)
      const replaced = counts.reduce((sum, count) => sum + count, 0)
      const failed = results.length - counts.length
      if (failed === 0) {
        yield* playlistStore.markRepaired(ALBUM_VIDEOS_REPAIR)
      }
      yield* Effect.logInfo(
        `Replaced album music videos with their songs: ${replaced} saved songs from ${albumIds.length} albums${failed > 0 ? `, ${failed} albums failed and wait for the next start` : ''}`,
      )
    }).pipe(
      Effect.catch(error =>
        Effect.logWarning('Could not replace album music videos', error),
      ),
    )
    yield* Effect.forkIn(replaceAlbumVideos, hubScope)

    const contextFor = (senderId: string) => ({
      now: Date.now(),
      senderId,
      isOnline,
      isWakeable,
      makeEntryId,
      random: Math.random,
    })

    const handle = (socket: Socket.Socket) =>
      Effect.gen(function* () {
        const writer = yield* socket.writer
        const reader = yield* socket.reader
        const mailbox = yield* Queue.sliding<string>(MAILBOX_SIZE)
        yield* Queue.take(mailbox).pipe(
          Effect.flatMap(text => writer.write(text)),
          Effect.forever,
          Effect.ignore,
          Effect.forkScoped,
        )

        const connectionId = nextConnectionId++
        let maybeDeviceId = Option.none<string>()
        let senderId = ''
        let received = 0

        yield* Effect.addFinalizer(() =>
          Option.match(maybeDeviceId, {
            onNone: () => Effect.void,
            onSome: deviceId =>
              Effect.gen(function* () {
                yield* lock.withPermits(1)(
                  Effect.sync(() => {
                    connections.delete(connectionId)
                    volumes.delete(connectionId)
                  }),
                )
                yield* apply(refresh)
                if (!isOnline(deviceId)) {
                  yield* FiberMap.run(
                    timers,
                    `lost:${deviceId}`,
                    Effect.sleep(PLAYER_GRACE).pipe(
                      Effect.andThen(
                        apply(current =>
                          isOnline(deviceId)
                            ? unchanged(current)
                            : playerLost(current, deviceId, Date.now()),
                        ),
                      ),
                    ),
                  )
                }
              }),
          }),
        )

        const receive = (message: Session.ClientMessage) =>
          Effect.gen(function* () {
            let maybeJoining = Option.none<Connection>()
            if (Option.isNone(maybeDeviceId)) {
              if (message._tag !== 'Hello') return
              maybeDeviceId = Option.some(message.deviceId)
              senderId = message.deviceId
              yield* FiberMap.remove(timers, `lost:${message.deviceId}`)
              yield* FiberMap.remove(timers, `wake:${message.deviceId}`)
              unreachable.delete(message.deviceId)
              if (knownDevices.size >= KNOWN_DEVICES_CAPACITY) {
                knownDevices.clear()
              }
              knownDevices.set(message.deviceId, {
                name: message.name,
                kind: message.kind,
              })
              // A phone that opens the app sees fresh TV power at once.
              if (message.kind === 'Web') {
                yield* Effect.forkIn(checkPower, hubScope)
              }
              maybeJoining = Option.some({
                deviceId: message.deviceId,
                name: message.name,
                kind: message.kind,
                mailbox,
                acked: () => received,
              })
            }
            const joining = maybeJoining
            const from = senderId
            // NOTE: progress comes every second, and a dragged volume slider
            // many times a second. Neither needs an answer.
            const maybeReplyTo =
              message._tag === 'Progress' || message._tag === 'SetDeviceVolume'
                ? Option.none<Connection>()
                : Option.orElse(joining, () =>
                    Option.fromNullishOr(connections.get(connectionId)),
                  )
            if (message._tag === 'SetDeviceVolume') {
              yield* forwardVolume(message.deviceId, message.level)
            }
            if (message._tag === 'TrackFailed') {
              yield* Effect.logWarning('A player could not play a song', {
                deviceId: senderId,
                entryId: message.entryId,
                error: message.message,
              })
            }
            if (message._tag === 'Progress') {
              maybeProgress = Option.some({
                deviceId: from,
                entryId: message.entryId,
                positionSeconds: message.positionSeconds,
                at: Date.now(),
              })
            }
            let maybePlayed = Option.none<Session.QueueTrack>()
            yield* apply(current => {
              maybePlayed = listen(current, from, message)
              // NOTE: a connection joins as its Hello is applied, and each
              // message is counted as it is applied, both under the lock. So
              // no state reaches a connection before it includes the Hello,
              // and none claims a message still waiting for the lock.
              if (Option.isSome(joining)) {
                connections.set(connectionId, joining.value)
              }
              received += 1
              return Match.value(message).pipe(
                Match.withReturnType<Outcome>(),
                Match.tag('Volume', ({ level }) => {
                  volumes.set(
                    connectionId,
                    level === null ? null : clampVolume(level),
                  )
                  return refresh(current)
                }),
                // NOTE: the device answers with `Volume` once it changed.
                Match.tag('SetDeviceVolume', () => unchanged(current)),
                Match.orElse(sessionMessage =>
                  update(current, sessionMessage, contextFor(from)),
                ),
              )
            }, maybeReplyTo)
            if (Option.isSome(maybePlayed)) {
              yield* countPlay(maybePlayed.value)
            }
          })

        yield* Effect.gen(function* () {
          while (true) {
            const frames = yield* reader.pull
            for (const frame of frames) {
              const text =
                typeof frame === 'string' ? frame : textDecoder.decode(frame)
              const maybeMessage = decodeClientMessage(text)
              if (Option.isSome(maybeMessage)) {
                yield* receive(maybeMessage.value)
              }
            }
          }
        }).pipe(Effect.ignore)
      }).pipe(Effect.ignore)

    const hasWebConnection = () => {
      for (const connection of connections.values()) {
        if (connection.kind === 'Web') return true
      }
      return false
    }

    /** Ask Home Assistant whether each TV is on, and tell phones when it changes. */
    const checkPower = Effect.forEach(
      waker.devices,
      device =>
        waker.isPoweredOn(device.id).pipe(
          Effect.flatMap(maybeOn => {
            const before = poweredOn.get(device.id)
            Option.match(maybeOn, {
              onNone: () => poweredOn.delete(device.id),
              onSome: on => poweredOn.set(device.id, on),
            })
            return before === poweredOn.get(device.id)
              ? Effect.void
              : apply(refresh)
          }),
        ),
      { discard: true },
    )

    yield* Effect.suspend(() =>
      hasWebConnection() ? checkPower : Effect.void,
    ).pipe(
      Effect.repeat(Schedule.spaced(POWER_POLL_INTERVAL)),
      Effect.forkIn(hubScope),
    )

    yield* readUtcOffsetMinutes.pipe(
      Effect.flatMap(minutes => {
        if (minutes === utcOffsetMinutes) return Effect.void
        utcOffsetMinutes = minutes
        return apply(refresh)
      }),
      Effect.repeat(Schedule.spaced(UTC_OFFSET_INTERVAL)),
      Effect.forkIn(hubScope),
    )

    const room: Room = {
      handle,
      states: SubscriptionRef.changes(latestState),
      quietSince: Effect.sync(() => quietSince),
      control: messages =>
        apply(current =>
          updateAll(
            current,
            messages,
            contextFor(waker.devices[0]?.id ?? AGENT_DEVICE_ID),
          ),
        ),
      playback: Effect.sync(() => ({
        state: toSessionState(model, devices()),
        maybeProgress,
        unreachable: [...unreachable],
      })),
      setVolume: (deviceId, level) =>
        Effect.suspend(() =>
          [...connections.values()].some(
            connection => connection.deviceId === deviceId,
          )
            ? Effect.as(forwardVolume(deviceId, level), true)
            : Effect.succeed(false),
        ),
    }
    return room
  })

/**
 * Every person's session, each a room of its own, made when one of their
 * devices first connects (the owner's at once, since the TV and the
 * deploy's quiet check read it) and saved to a file of its own.
 */
export const SessionHubLive = Layer.effect(SessionHub)(
  Effect.gen(function* () {
    const waker = yield* TvWaker
    const libraries = yield* Libraries
    const prefetcher = yield* Prefetcher
    const audioStore = yield* AudioStore
    const scope = yield* Scope.Scope
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const context = yield* Effect.context<
      | AudioStore
      | Prefetcher
      | YouTubeMusic
      | TimedLyrics
      | FileSystem.FileSystem
      | Path.Path
      | ChildProcessSpawner.ChildProcessSpawner
    >()
    const home = yield* Config.String('HOME').pipe(Config.withDefault('/tmp'))
    const homeFile = yield* Config.String('SESSION_STATE_PATH').pipe(
      Config.withDefault(
        path.join(home, '.local', 'share', 'music', 'session.json'),
      ),
    )
    const savedFileOf = (owner: string) =>
      owner === HOME_OWNER
        ? homeFile
        : path.join(path.dirname(homeFile), 'sessions', `${owner}.json`)
    const rooms = new Map<
      string,
      { readonly room: Room; readonly scope: Scope.Closeable }
    >()
    const lock = yield* Semaphore.make(1)

    const roomOf = (owner: string) =>
      lock.withPermits(1)(
        Effect.gen(function* () {
          const existing = rooms.get(owner)
          if (existing !== undefined) return existing.room
          const roomScope = yield* Scope.fork(scope)
          const playlistStore = yield* libraries.of(owner)
          const room = yield* makeRoom({
            owner,
            savedFile: savedFileOf(owner),
            playlistStore,
            waker: owner === HOME_OWNER ? waker : noWaker,
          }).pipe(Scope.provide(roomScope), Effect.provideContext(context))
          rooms.set(owner, { room, scope: roomScope })
          return room
        }),
      )

    const homeRoom = yield* roomOf(HOME_OWNER)

    return SessionHub.of({
      handle: (socket, owner) =>
        Effect.flatMap(roomOf(owner), room => room.handle(socket)),
      states: homeRoom.states,
      control: homeRoom.control,
      playback: homeRoom.playback,
      setVolume: homeRoom.setVolume,
      quietSince: Effect.suspend(() =>
        Effect.forEach([...rooms.values()], entry => entry.room.quietSince),
      ).pipe(
        Effect.map(times =>
          times.some(time => time === null)
            ? null
            : Math.max(...times.filter(time => time !== null)),
        ),
      ),
      forget: owner =>
        owner === HOME_OWNER
          ? Effect.void
          : lock.withPermits(1)(
              Effect.gen(function* () {
                const existing = rooms.get(owner)
                rooms.delete(owner)
                if (existing !== undefined) {
                  yield* Scope.close(existing.scope, Exit.void)
                }
                yield* fs.remove(savedFileOf(owner)).pipe(Effect.ignore)
                // Their songs no longer need getting ready, or keeping.
                yield* prefetcher.plan(`Queue:${owner}`, [])
                yield* prefetcher.plan(`Page:${owner}`, [])
                yield* audioStore.protect(owner, [])
              }),
            ),
    })
  }),
)

/** What `GET /session/quiet` answers. */
export const QuietReport = Schema.Struct({
  playing: Schema.Boolean,
  /** How long nothing has played, in whole seconds; 0 while it plays. */
  quietSeconds: Schema.Number,
})

const encodeQuietReport = HttpServerResponse.schemaJson(QuietReport)

/**
 * `GET /session`: the session WebSocket. `GET /session/quiet`: whether music
 * plays, so `scripts/activate-release.sh` restarts the server only once it
 * has been quiet for a while.
 */
export const SessionRoutes = HttpRouter.use(router =>
  Effect.gen(function* () {
    const hub = yield* SessionHub
    yield* router.add(
      'GET',
      `${Session.SESSION_PATH}/quiet`,
      hub.quietSince.pipe(
        Effect.flatMap(since =>
          encodeQuietReport({
            playing: since === null,
            quietSeconds:
              since === null
                ? 0
                : Math.max(0, Math.floor((Date.now() - since) / 1000)),
          }),
        ),
        Effect.orDie,
      ),
    )
    yield* router.add(
      'GET',
      Session.SESSION_PATH,
      Effect.gen(function* () {
        const request = yield* HttpServerRequest.HttpServerRequest
        const socket = yield* Effect.orDie(request.upgrade)
        yield* hub.handle(socket, ownerOf(request.headers))
        return HttpServerResponse.empty()
      }),
    )
  }),
)

/**
 * `POST /session/resync`: how long a phone took to show the session as it
 * is after coming back on screen (`Session.ResyncReport`), for this server's
 * log.
 */
export const ResyncReportRoute = HttpRouter.add(
  'POST',
  Session.RESYNC_REPORT_PATH,
  Effect.gen(function* () {
    const request = yield* HttpServerRequest.HttpServerRequest
    const report = yield* HttpServerRequest.schemaBodyJson(Session.ResyncReport)
    yield* Effect.logInfo('A phone caught up after coming back', {
      ...report,
      owner: ownerOf(request.headers),
    })
    return HttpServerResponse.empty({ status: 204 })
  }).pipe(
    Effect.catch(() =>
      Effect.succeed(HttpServerResponse.empty({ status: 400 })),
    ),
  ),
)
