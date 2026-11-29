import { Array, Effect, FileSystem, Option, Order, Path, Schema } from 'effect'

/*
 * Karaoke tracks on disk: a folder per song, `<videoId>/`, holding
 * `instrumental.m4a`, `vocals.m4a`, the vocals' pitch track (`pitch.json`),
 * and `track.json`, written last, so a
 * folder is a track only once it has it. A track being made goes in
 * `<videoId>.part/` and becomes `<videoId>/` in one rename. The folders are
 * kept under a size cap, the least recently used dropped first (`track.json`'s
 * time marks the last use).
 */

/** Changes when tracks come out differently, so old ones are made again. */
export const KARAOKE_VERSION = 2

export const PARTS = ['instrumental', 'vocals'] as const
export type KaraokePart = (typeof PARTS)[number]

const TRACK_FILE = 'track.json'
const PART_SUFFIX = '.part'
/** Evicting stops once the cache is this share of its cap. */
const EVICT_TO_FRACTION = 0.9

const StoredTrack = Schema.Struct({
  version: Schema.Number,
  videoId: Schema.String,
  madeAt: Schema.Number,
})
const StoredJson = Schema.fromJsonString(Schema.toCodecJson(StoredTrack))
const decodeStored = Schema.decodeUnknownOption(StoredJson)
const encodeStored = Schema.encodeSync(StoredJson)

/** `track.json`'s text for a track made at `madeAt`. */
export const trackText = (videoId: string, madeAt: number): string =>
  encodeStored({ version: KARAOKE_VERSION, videoId, madeAt })

/** Whether `text` is the `track.json` of a track of this version. */
export const isCurrentTrack = (text: string): boolean =>
  Option.match(decodeStored(text), {
    onNone: () => false,
    onSome: stored => stored.version === KARAOKE_VERSION,
  })

/** A track on disk: its files' combined size, and when last used. */
export interface CachedTrack {
  readonly name: string
  readonly size: number
  readonly usedAt: number
}

/** The tracks to delete, least recently used first, to get under the cap. */
export const tracksToEvict = (
  cached: ReadonlyArray<CachedTrack>,
  maxBytes: number,
): ReadonlyArray<CachedTrack> => {
  const total = cached.reduce((sum, track) => sum + track.size, 0)
  if (total <= maxBytes) return []
  const evicted: Array<CachedTrack> = []
  let left = total
  for (const track of Array.sort(
    cached,
    Order.mapInput(Order.Number, (t: CachedTrack) => t.usedAt),
  )) {
    if (left <= maxBytes * EVICT_TO_FRACTION) break
    evicted.push(track)
    left -= track.size
  }
  return evicted
}

export interface KaraokeCache {
  readonly folder: (videoId: string) => string
  readonly partFolder: (videoId: string) => string
  readonly file: (videoId: string, part: KaraokePart) => string
  /** The track's `pitch.json`. */
  readonly pitchFile: (videoId: string) => string
  /** Whether the song's track is made, by this version. */
  readonly isReady: (videoId: string) => Effect.Effect<boolean>
  /** Marks the song's track used, for eviction. */
  readonly touch: (videoId: string) => Effect.Effect<void>
  /** Makes the track in the song's `.part` folder its track. */
  readonly keep: (
    videoId: string,
    madeAt: number,
  ) => Effect.Effect<void, string>
  /** Deletes the song's `.part` folder. */
  readonly dropPart: (videoId: string) => Effect.Effect<void>
  /**
   * Trims the cache under its cap; with `strays`, also deletes every `.part`
   * folder, which only a run that ended mid-track leaves.
   */
  readonly evict: (strays: boolean) => Effect.Effect<void>
}

export const makeKaraokeCache = (
  fs: FileSystem.FileSystem,
  path: Path.Path,
  directory: string,
  maxBytes: number,
): KaraokeCache => {
  const folder = (videoId: string) => path.join(directory, videoId)
  const partFolder = (videoId: string) =>
    path.join(directory, `${videoId}${PART_SUFFIX}`)
  const file = (videoId: string, part: KaraokePart) =>
    path.join(folder(videoId), `${part}.m4a`)
  const trackFile = (videoId: string) => path.join(folder(videoId), TRACK_FILE)
  const pitchFile = (videoId: string) =>
    path.join(folder(videoId), 'pitch.json')

  const isReady = (videoId: string) =>
    fs.readFileString(trackFile(videoId)).pipe(
      Effect.map(isCurrentTrack),
      Effect.orElseSucceed(() => false),
    )

  const touch = (videoId: string) =>
    Effect.ignore(fs.utimes(trackFile(videoId), new Date(), new Date()))

  const dropPart = (videoId: string) =>
    Effect.ignore(fs.remove(partFolder(videoId), { recursive: true }))

  const sizeOf = (dir: string) =>
    Effect.gen(function* () {
      const names = yield* fs.readDirectory(dir)
      const sizes = yield* Effect.forEach(names, name =>
        fs.stat(path.join(dir, name)).pipe(
          Effect.map(info => Number(info.size)),
          Effect.orElseSucceed(() => 0),
        ),
      )
      return sizes.reduce((sum, size) => sum + size, 0)
    })

  const evict = (strays: boolean) =>
    Effect.gen(function* () {
      const names = yield* fs.readDirectory(directory)
      const tracks: Array<CachedTrack> = []
      for (const name of names) {
        if (name.endsWith(PART_SUFFIX)) {
          if (strays) {
            yield* Effect.ignore(
              fs.remove(path.join(directory, name), { recursive: true }),
            )
          }
          continue
        }
        const info = yield* fs
          .stat(path.join(directory, name, TRACK_FILE))
          .pipe(Effect.option)
        if (Option.isNone(info)) continue
        tracks.push({
          name,
          size: yield* sizeOf(path.join(directory, name)).pipe(
            Effect.orElseSucceed(() => 0),
          ),
          usedAt: Option.match(info.value.mtime, {
            onNone: () => 0,
            onSome: date => date.getTime(),
          }),
        })
      }
      yield* Effect.forEach(
        tracksToEvict(tracks, maxBytes),
        track =>
          Effect.ignore(
            fs.remove(path.join(directory, track.name), { recursive: true }),
          ),
        { discard: true },
      )
    }).pipe(Effect.ignore)

  const keep = (videoId: string, madeAt: number) =>
    Effect.gen(function* () {
      yield* fs.writeFileString(
        path.join(partFolder(videoId), TRACK_FILE),
        trackText(videoId, madeAt),
      )
      yield* fs.remove(folder(videoId), { recursive: true, force: true })
      yield* fs.rename(partFolder(videoId), folder(videoId))
    }).pipe(Effect.mapError(error => error.message))

  return {
    folder,
    partFolder,
    file,
    pitchFile,
    isReady,
    touch,
    keep,
    dropPart,
    evict,
  }
}
