import { Effect, FileSystem, Option, Path, Schema, Stream } from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'
import { fileURLToPath } from 'node:url'

import type { Tv } from '@music/shared'

import { SYNC_SCORE, align, onsetEnvelope, soundtrack } from './align.ts'

/*
 * Rendering one song's stage: everything Blender needs goes in a work
 * folder of the song's (the analysis, the cover, the music video made
 * quick to seek, and where it sits against the song), `stage.py` draws
 * every frame into it, and ffmpeg encodes the frames into the raw H.264
 * stream the TV decodes, indexed frame by frame. The folder is kept until
 * the stream is made, so a render stopped by a restart goes on where it
 * left off: frames on disk are kept, and the video is not fetched again.
 */

export const STAGE_FPS = 30
export const STAGE_WIDTH = 1280
export const STAGE_HEIGHT = 720
/** A keyframe, with its parameter sets, every second. */
export const KEYFRAME_EVERY = 30

export class StageError extends Schema.TaggedError<StageError>()('StageError', {
  videoId: Schema.String,
  /** `NoBlender`: Blender is missing; `Failed`: anything else. */
  reason: Schema.Literals(['NoBlender', 'Failed']),
  message: Schema.String,
}) {}

export interface StageTools {
  readonly blender: string
  readonly ffmpeg: string
  readonly ffprobe: string
  readonly ytDlp: string
  readonly jsRuntime: string
}

/** What a song's stage is made from. */
export interface StageInputs {
  readonly videoId: string
  readonly analysis: Tv.TvAnalysis
  /** The cover, as a JPEG. */
  readonly cover: Uint8Array
  /** The song's audio on disk, to line its music video up with. */
  readonly songAudio: string
  /** The song's montage and its atlas on disk, when it has one. */
  readonly montage: Option.Option<{
    readonly montage: Tv.TvMontage
    readonly atlasFile: string
  }>
}

/** A rendered stage: its stream, and where each frame starts in it. */
export interface Rendered {
  readonly stream: string
  /** Each frame's start, then the stream's length. */
  readonly offsets: ReadonlyArray<number>
}

/** `stage.py` exits with this to be started again, resuming (its memory grew). */
export const BLENDER_RESTART = 75
/** Runs of Blender a render may take, restarts included. */
const MAX_BLENDER_RUNS = 20

/** Frames in a song of `seconds`: as many as `stage.py` draws. */
export const frameCount = (seconds: number): number =>
  Math.floor(seconds * STAGE_FPS)

/** Blender's progress line (`FRAME n/total seconds-a-frame`), read. */
export const progressOf = (
  line: string,
): Option.Option<{ readonly done: number; readonly total: number }> => {
  const match = /^FRAME (\d+)\/(\d+)/u.exec(line)
  return match === null
    ? Option.none()
    : Option.some({ done: Number(match[1]), total: Number(match[2]) })
}

const Packets = Schema.Struct({
  packets: Schema.Array(
    Schema.Struct({
      pos: Schema.NumberFromString,
      size: Schema.NumberFromString,
      flags: Schema.String,
    }),
  ),
})
const decodePackets = Schema.decodeUnknownOption(Schema.fromJsonString(Packets))

/**
 * The frame index of a raw H.264 stream of `length` bytes, from
 * ffprobe's packets as JSON: each frame's start, then the length. None
 * unless the packets run back to back, there are `frames` of them, and
 * every `KEYFRAME_EVERY`th, from the first, is a keyframe.
 */
export const indexOf = (
  json: string,
  length: number,
  frames: number,
): Option.Option<ReadonlyArray<number>> =>
  Option.flatMap(decodePackets(json), ({ packets }) => {
    if (packets.length !== frames) return Option.none()
    const offsets: Array<number> = []
    let at = 0
    for (const [index, packet] of packets.entries()) {
      if (packet.pos !== at) return Option.none()
      if (index % KEYFRAME_EVERY === 0 && !packet.flags.startsWith('K')) {
        return Option.none()
      }
      offsets.push(at)
      at += packet.size
    }
    if (at !== length) return Option.none()
    offsets.push(length)
    return Option.some(offsets)
  })

/** Where the music video sits against the song, kept in the work folder. */
const Placement = Schema.Struct({
  offset: Schema.Number,
  synced: Schema.Boolean,
})
const decodePlacement = Schema.decodeUnknownOption(
  Schema.fromJsonString(Placement),
)

/** The music video's format: 720p at most, H.264 where there is one. */
const VIDEO_FORMAT =
  'bv*[height<=720][vcodec^=avc1]+ba/bv*[height<=720]+ba/b[height<=720]'

export const renderStage = (
  inputs: StageInputs,
  workDir: string,
  tools: StageTools,
): Effect.Effect<
  Rendered,
  StageError,
  FileSystem.FileSystem | Path.Path | ChildProcessSpawner.ChildProcessSpawner
> =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const { videoId } = inputs
    const fail = (message: string) =>
      new StageError({ videoId, reason: 'Failed', message })
    const at = (name: string) => path.join(workDir, name)
    const exists = (file: string) =>
      fs.exists(file).pipe(Effect.orElseSucceed(() => false))

    /** Runs a program at low priority: its exit code, its log's tail. */
    const run = (
      command: string,
      args: ReadonlyArray<string>,
      onLine: (line: string) => Effect.Effect<void> = () => Effect.void,
    ) =>
      Effect.gen(function* () {
        const handle = yield* spawner.spawn(
          ChildProcess.make('nice', ['-n', '19', command, ...args]),
        )
        const [, log, exitCode] = yield* Effect.all(
          [
            handle.stdout.pipe(
              Stream.decodeText(),
              Stream.splitLines,
              Stream.runForEach(onLine),
            ),
            Stream.mkString(Stream.decodeText(handle.stderr)),
            handle.exitCode,
          ],
          { concurrency: 'unbounded' },
        )
        return { exitCode, log: log.trim().slice(-600) }
      }).pipe(
        Effect.scoped,
        Effect.catchTag('PlatformError', error =>
          Effect.fail(fail(`${command}: ${error.message}`)),
        ),
      )

    yield* fs.makeDirectory(at('frames'), { recursive: true })
    yield* fs.writeFileString(
      at('analysis.json'),
      JSON.stringify(inputs.analysis),
    )
    yield* fs.writeFile(at('cover.jpg'), inputs.cover)

    // The music video, quick to seek, and where it sits against the song.
    const montage = Option.getOrUndefined(inputs.montage)
    const musicVideoId =
      montage?.montage.source === 'Video' ? montage.montage.musicVideoId : null
    const picks =
      montage === undefined
        ? []
        : [...montage.montage.frames]
            .filter(frame => frame.seconds !== null)
            .sort((a, b) => b.busyness - a.busyness)
            .map(frame => frame.seconds)
    const video =
      musicVideoId === null
        ? Option.none<{ readonly offset: number; readonly synced: boolean }>()
        : yield* Effect.gen(function* () {
            const seekable = at('video.avi')
            const placed = at('video.json')
            if ((yield* exists(seekable)) && (yield* exists(placed))) {
              const saved = decodePlacement(yield* fs.readFileString(placed))
              if (Option.isSome(saved)) return saved
            }
            const download = at('video.mp4')
            const fetched = yield* run(tools.ytDlp, [
              '--js-runtimes',
              tools.jsRuntime,
              '--no-playlist',
              '--no-warnings',
              '--quiet',
              '--no-progress',
              '--format',
              VIDEO_FORMAT,
              '--merge-output-format',
              'mp4',
              '--output',
              download,
              `https://www.youtube.com/watch?v=${musicVideoId}`,
            ])
            if (fetched.exitCode !== 0) {
              return yield* Effect.fail(
                fail(`yt-dlp exited ${fetched.exitCode}: ${fetched.log}`),
              )
            }
            const made = yield* run(tools.ffmpeg, [
              '-nostdin',
              '-hide_banner',
              '-loglevel',
              'error',
              '-y',
              '-threads',
              '4',
              '-i',
              download,
              '-an',
              '-vf',
              'scale=960:540:force_original_aspect_ratio=increase,crop=960:540',
              '-c:v',
              'mjpeg',
              '-q:v',
              '4',
              seekable,
            ])
            if (made.exitCode !== 0) {
              return yield* Effect.fail(
                fail(`ffmpeg exited ${made.exitCode}: ${made.log}`),
              )
            }
            const [videoSound, songSound] = yield* Effect.all([
              soundtrack(tools.ffmpeg, download),
              soundtrack(tools.ffmpeg, inputs.songAudio),
            ]).pipe(Effect.mapError(fail))
            const found = align(
              onsetEnvelope(videoSound),
              onsetEnvelope(songSound),
            )
            const saved = {
              offset: found.offsetSeconds,
              synced: found.score >= SYNC_SCORE,
            }
            yield* Effect.logInfo(
              'Stage: music video placed',
              videoId,
              musicVideoId,
              `offset ${found.offsetSeconds.toFixed(2)} s`,
              `score ${found.score.toFixed(2)}`,
              saved.synced ? 'in time' : 'cut to the beat',
            )
            yield* fs.writeFileString(placed, JSON.stringify(saved))
            yield* Effect.ignore(fs.remove(download))
            return Option.some(saved)
          }).pipe(
            // Without its video, the song's stage shows its montage's pictures.
            Effect.catch(error =>
              Effect.logWarning(
                'Stage: no music video, so its pictures',
                videoId,
                error instanceof StageError ? error.message : String(error),
              ).pipe(Effect.as(Option.none())),
            ),
          )
    const job = {
      analysis: at('analysis.json'),
      cover: at('cover.jpg'),
      out: at('frames'),
      fps: STAGE_FPS,
      width: STAGE_WIDTH,
      height: STAGE_HEIGHT,
      samples: 16,
      video: Option.match(video, {
        onNone: () => null,
        onSome: placed => ({
          path: at('video.avi'),
          fps: 29.97,
          synced: placed.synced,
          offset: placed.offset,
          picks,
        }),
      }),
      atlas:
        Option.isNone(video) && montage !== undefined
          ? {
              path: montage.atlasFile,
              columns: montage.montage.columns,
              rows: montage.montage.rows,
              count: montage.montage.frames.length,
              aspect: montage.montage.cellWidth / montage.montage.cellHeight,
            }
          : null,
    }
    yield* fs.writeFileString(at('job.json'), JSON.stringify(job))

    // Every frame, in Blender.
    const frames = frameCount(inputs.analysis.durationSeconds)
    const script = fileURLToPath(new URL('./stage.py', import.meta.url))
    let logged = 0
    const started = Date.now()
    const draw = run(
      tools.blender,
      ['-b', '--factory-startup', '--python', script, '--', at('job.json')],
      line =>
        Option.match(progressOf(line), {
          onNone: () => Effect.void,
          onSome: ({ done, total }) => {
            const tenth = Math.floor((done / total) * 10)
            if (tenth <= logged) return Effect.void
            logged = tenth
            return Effect.logInfo(
              `Stage: ${videoId} ${tenth * 10}% drawn`,
              `${((Date.now() - started) / 60_000).toFixed(1)} min`,
            )
          },
        }),
    )
    // Blender stops itself when its memory grows too far (`stage.py`,
    // RESTART_CODE); another run resumes from the last frame drawn.
    let drawn = yield* draw
    for (
      let runs = 1;
      drawn.exitCode === BLENDER_RESTART && runs < MAX_BLENDER_RUNS;
      runs++
    ) {
      yield* Effect.logInfo(
        `Stage: ${videoId} restarting Blender`,
        drawn.log.split('\n').at(-1),
      )
      drawn = yield* draw
    }
    if (drawn.exitCode !== 0) {
      return yield* fail(`Blender exited ${drawn.exitCode}: ${drawn.log}`)
    }

    // The frames as the TV's stream, and its index.
    const stream = at('stage.h264')
    const encoded = yield* run(tools.ffmpeg, [
      '-nostdin',
      '-hide_banner',
      '-loglevel',
      'error',
      '-y',
      '-framerate',
      String(STAGE_FPS),
      '-i',
      at('frames/%06d.jpg'),
      '-frames:v',
      String(frames),
      '-threads',
      '4',
      '-c:v',
      'libx264',
      '-preset',
      'medium',
      '-profile:v',
      'high',
      '-level',
      '4.0',
      // Limited-range BT.709, tagged so: the JPEG frames are full range,
      // which ffmpeg keeps (yuvj420p), and the TV's decoder reads every
      // stream as limited range, blowing the lights out to white.
      '-vf',
      'scale=in_range=pc:in_color_matrix=bt601:out_range=tv:out_color_matrix=bt709,format=yuv420p',
      '-color_range',
      'tv',
      '-colorspace',
      'bt709',
      '-color_primaries',
      'bt709',
      '-color_trc',
      'bt709',
      '-g',
      String(KEYFRAME_EVERY),
      '-keyint_min',
      String(KEYFRAME_EVERY),
      '-sc_threshold',
      '0',
      '-bf',
      '0',
      '-crf',
      '21',
      '-maxrate',
      '4M',
      '-bufsize',
      '8M',
      '-x264-params',
      'repeat-headers=1',
      '-f',
      'h264',
      stream,
    ])
    if (encoded.exitCode !== 0) {
      return yield* fail(`ffmpeg exited ${encoded.exitCode}: ${encoded.log}`)
    }
    let probed = ''
    const probe = yield* run(
      tools.ffprobe,
      [
        '-v',
        'error',
        '-f',
        'h264',
        '-show_entries',
        'packet=pos,size,flags',
        '-of',
        'json=compact=1',
        stream,
      ],
      line =>
        Effect.sync(() => {
          probed += line
        }),
    )
    if (probe.exitCode !== 0) {
      return yield* fail(`ffprobe exited ${probe.exitCode}: ${probe.log}`)
    }
    const length = Number((yield* fs.stat(stream)).size)
    const offsets = indexOf(probed, length, frames)
    if (Option.isNone(offsets)) {
      return yield* fail('the encoded stream does not index frame by frame')
    }
    return { stream, offsets: offsets.value }
  }).pipe(
    Effect.catchTag('PlatformError', error =>
      Effect.fail(
        new StageError({
          videoId: inputs.videoId,
          reason: 'Failed',
          message: error.message,
        }),
      ),
    ),
  )
