import { Duration, Effect, FileSystem, Option, Schema, Stream } from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'

import { AnnexBIndexer, type IndexedFrame, keyframeProblem } from './stream.ts'

/*
 * Rendering one song's film: `music-film` draws the TV's visuals for the
 * song frame by frame on the GPU and writes them as raw NV12 to its
 * stdout, straight into ffmpeg's stdin through an OS pipe (a shell
 * pipeline: the frames are gigabytes a second, too many to pass through
 * this process), and ffmpeg encodes them to the raw H.264 stream the TV
 * decodes. That stream comes back here, is written to the film's file and
 * indexed frame by frame as it comes (`stream.ts`), so the film can be
 * served while it is still being made. Both programs run `nice`d, in one
 * process group, which is killed whole when the render is interrupted.
 */

export class FilmError extends Schema.TaggedError<FilmError>()('FilmError', {
  videoId: Schema.String,
  message: Schema.String,
}) {}

/** How films are drawn and encoded. Part of the cache key (`engineKey`). */
export interface FilmSettings {
  readonly width: number
  readonly height: number
  readonly fps: number
  /** A keyframe this many frames apart: one a second. */
  readonly keyframeEvery: number
  /** `music-film --quality`. */
  readonly quality: string
  /** The GPU `music-film` draws on (`--gpu`), for songs up next. */
  readonly renderGpu: number
  /** The one it draws on for a song someone waits for: the fastest. */
  readonly urgentGpu: number
  /** The encoder: NVENC on `encodeGpu`, or libx264 on the CPU. */
  readonly encoder: 'nvenc' | 'x264'
  /** The GPU NVENC runs on, as `nvidia-smi` numbers them. */
  readonly encodeGpu: number
  /** Constant quality: NVENC's `-cq`, x264's `-crf`. */
  readonly cq: number
  /** The bitrate's cap, in Mbit/s. */
  readonly maxMbps: number
}

export interface FilmTools {
  readonly renderer: string
  readonly ffmpeg: string
}

/** The files a song's film is drawn from, already on disk. */
export interface FilmInputFiles {
  /** The song, f32le mono 44.1 kHz. */
  readonly pcm: string
  /** The song's analysis, as `/tv/analysis` serves it. */
  readonly analysis: string
  /** What the film is told beyond them (`script.ts`). */
  readonly script: string
  readonly cover: Option.Option<string>
  readonly depth: Option.Option<string>
  readonly montage: Option.Option<{
    readonly atlas: string
    readonly meta: string
  }>
}

/** How a render is going, as `music-film` reports it. */
export type Progress =
  | { readonly _tag: 'Started'; readonly frames: number }
  | {
      readonly _tag: 'Frame'
      readonly done: number
      readonly frames: number
      readonly fps: number
    }

/** One of `music-film`'s stderr lines, read. */
export const progressOf = (line: string): Option.Option<Progress> => {
  const frame = /^film: frame (\d+)\/(\d+) ([\d.]+) fps/u.exec(line)
  if (frame !== null) {
    return Option.some({
      _tag: 'Frame',
      done: Number(frame[1]),
      frames: Number(frame[2]),
      fps: Number(frame[3]),
    })
  }
  const started = /^film: \d+x\d+ [\d.]+ fps (\d+) frames/u.exec(line)
  return started === null
    ? Option.none()
    : Option.some({ _tag: 'Started', frames: Number(started[1]) })
}

/** `music-film`'s arguments for one song. */
export const rendererArgs = (
  files: FilmInputFiles,
  settings: FilmSettings,
): ReadonlyArray<string> => [
  '--pcm',
  files.pcm,
  '--analysis',
  files.analysis,
  '--script',
  files.script,
  ...Option.match(files.cover, {
    onNone: () => [],
    onSome: cover => ['--cover', cover],
  }),
  ...Option.match(files.depth, {
    onNone: () => [],
    onSome: depth => ['--depth', depth],
  }),
  ...Option.match(files.montage, {
    onNone: () => [],
    onSome: montage => [
      '--montage',
      montage.atlas,
      '--montage-meta',
      montage.meta,
    ],
  }),
  '--width',
  String(settings.width),
  '--height',
  String(settings.height),
  '--fps',
  String(settings.fps),
  '--gpu',
  String(settings.renderGpu),
  '--quality',
  settings.quality,
  // Half the bytes of RGBA: reading frames back from the GPU is what a
  // render waits for, and the film is 4:2:0 in the end anyway.
  '--format',
  'nv12',
]

/**
 * ffmpeg's arguments: raw NV12 frames on stdin to raw H.264 on stdout.
 * `music-film` converts each frame on the GPU to limited-range BT.709,
 * which the TV's decoder takes every stream for (as the stage films
 * learned, #122); the stream is tagged so in the SPS itself
 * (`h264_metadata`). No B-frames, so
 * frames decode in the order they show; an IDR keyframe exactly every
 * `keyframeEvery` frames, never one on a scene cut, each with its SPS and
 * PPS (`repeat-headers`; NVENC repeats them on its own without a global
 * header); and a delimiter before each frame, for the index.
 */
export const encoderArgs = (settings: FilmSettings): ReadonlyArray<string> => {
  const maxrate = `${settings.maxMbps}M`
  const bufsize = `${settings.maxMbps * 2}M`
  const gop = String(settings.keyframeEvery)
  const codec =
    settings.encoder === 'nvenc'
      ? [
          '-c:v',
          'h264_nvenc',
          '-gpu',
          String(settings.encodeGpu),
          '-preset',
          'p5',
          '-tune',
          'hq',
          '-rc',
          'vbr',
          '-cq',
          String(settings.cq),
          '-b:v',
          '0',
          '-maxrate',
          maxrate,
          '-bufsize',
          bufsize,
          '-no-scenecut',
          '1',
          '-strict_gop',
          '1',
          '-forced-idr',
          '1',
          '-aud',
          '1',
        ]
      : [
          '-c:v',
          'libx264',
          '-preset',
          'veryfast',
          '-crf',
          String(settings.cq),
          '-maxrate',
          maxrate,
          '-bufsize',
          bufsize,
          '-keyint_min',
          gop,
          '-sc_threshold',
          '0',
          '-x264-params',
          'repeat-headers=1:aud=1',
        ]
  return [
    '-nostdin',
    '-hide_banner',
    '-loglevel',
    'error',
    '-f',
    'rawvideo',
    '-pix_fmt',
    'nv12',
    '-color_range',
    'tv',
    '-colorspace',
    'bt709',
    '-s',
    `${settings.width}x${settings.height}`,
    '-r',
    String(settings.fps),
    '-i',
    'pipe:0',
    '-an',
    '-vf',
    'format=yuv420p',
    '-color_range',
    'tv',
    '-colorspace',
    'bt709',
    '-color_primaries',
    'bt709',
    '-color_trc',
    'bt709',
    ...codec,
    '-profile:v',
    'high',
    '-level',
    '4.2',
    '-g',
    gop,
    '-bf',
    '0',
    // The colour description, written into the SPS whatever the encoder
    // kept of the flags above: NVENC drops the primaries and transfer.
    '-bsf:v',
    'h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0',
    // Each frame out as soon as it is encoded, so it can be served.
    '-flush_packets',
    '1',
    '-f',
    'h264',
    'pipe:1',
  ]
}

/** `value` as one shell word. */
export const shellQuote = (value: string): string =>
  `'${value.replaceAll("'", `'\\''`)}'`

const NICE = '15'

/**
 * The bash script that runs `music-film | ffmpeg`, both `nice`d, and fails
 * when either does, saying which. GPUs are numbered as `nvidia-smi`
 * numbers them (`CUDA_DEVICE_ORDER=PCI_BUS_ID`); CUDA's own order puts
 * the fastest first.
 */
export const pipelineScript = (
  tools: FilmTools,
  renderer: ReadonlyArray<string>,
  encoder: ReadonlyArray<string>,
): string => {
  const command = (program: string, args: ReadonlyArray<string>) =>
    ['nice', '-n', NICE, program, ...args].map(shellQuote).join(' ')
  return [
    'export CUDA_DEVICE_ORDER=PCI_BUS_ID',
    `${command(tools.renderer, renderer)} | ${command(tools.ffmpeg, encoder)}`,
    'status=("${PIPESTATUS[@]}")',
    'if [ "${status[0]}" != 0 ] || [ "${status[1]}" != 0 ]; then',
    '  echo "film-pipeline: music-film exited ${status[0]}, ffmpeg exited ${status[1]}" >&2',
    '  exit 1',
    'fi',
  ].join('\n')
}

/** How long the pipeline gets to end after SIGTERM before SIGKILL. */
const KILL_AFTER = Duration.seconds(2)
/** stderr lines kept for a failure's message. */
const LOG_LINES = 12

/** A render's index as it grows, for the service to serve from. */
export interface RenderSink {
  /** The renderer said how many frames the film will have. */
  readonly onStarted: (frames: number) => void
  /** The renderer's latest progress. */
  readonly onProgress: (fps: number) => void
  /** More frames are complete in the file (`frames` is all of them). */
  readonly onFrames: (
    frames: ReadonlyArray<IndexedFrame>,
    readyBytes: number,
  ) => void
}

/** A finished render: each frame's start, then the stream's length. */
export interface Rendered {
  readonly offsets: ReadonlyArray<number>
  readonly frames: number
}

/**
 * Renders a film into `streamFile`, telling `sink` as frames complete.
 * Interrupting it kills both programs.
 */
export const renderFilm = (options: {
  readonly videoId: string
  readonly tools: FilmTools
  readonly settings: FilmSettings
  readonly files: FilmInputFiles
  readonly streamFile: string
  readonly sink: RenderSink
}): Effect.Effect<
  Rendered,
  FilmError,
  FileSystem.FileSystem | ChildProcessSpawner.ChildProcessSpawner
> =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const { videoId, settings, sink } = options
    const fail = (message: string) => new FilmError({ videoId, message })

    const script = pipelineScript(
      options.tools,
      rendererArgs(options.files, settings),
      encoderArgs(settings),
    )
    const file = yield* fs.open(options.streamFile, { flag: 'w' })
    const handle = yield* spawner.spawn(
      ChildProcess.make('bash', ['-c', script], {
        forceKillAfter: KILL_AFTER,
      }),
    )
    const indexer = new AnnexBIndexer()
    let expected: number | null = null
    const log: Array<string> = []
    const onLine = (line: string) =>
      Effect.sync(() => {
        Option.match(progressOf(line), {
          onNone: () => {
            if (line.trim() === '') return
            log.push(line)
            if (log.length > LOG_LINES) log.shift()
          },
          onSome: progress => {
            if (progress._tag === 'Started') {
              expected = progress.frames
              sink.onStarted(progress.frames)
            } else {
              sink.onProgress(progress.fps)
            }
          },
        })
      })
    const [, , exitCode] = yield* Effect.all(
      [
        Stream.runForEach(handle.stdout, chunk =>
          Effect.gen(function* () {
            yield* file.writeAll(chunk)
            const before = indexer.frames.length
            indexer.push(chunk)
            if (indexer.frames.length > before) {
              sink.onFrames(indexer.frames, indexer.readyBytes)
            }
          }),
        ),
        handle.stderr.pipe(
          Stream.decodeText(),
          Stream.splitLines,
          Stream.runForEach(onLine),
        ),
        handle.exitCode,
      ],
      { concurrency: 'unbounded' },
    )
    if (exitCode !== 0) {
      return yield* fail(
        `the render exited ${exitCode}: ${log.join(' | ').slice(-800)}`,
      )
    }
    indexer.finish()
    const frames = indexer.frames
    if (frames.length === 0) {
      return yield* fail('the encoder wrote no frames')
    }
    if (expected !== null && frames.length !== expected) {
      return yield* fail(
        `the stream has ${frames.length} frames, not ${String(expected)}`,
      )
    }
    if (indexer.strayNals > 0 || frames[0]?.offset !== 0) {
      return yield* fail('the stream does not start with a frame delimiter')
    }
    const problem = keyframeProblem(frames, settings.keyframeEvery)
    if (problem !== null) return yield* fail(problem)
    sink.onFrames(frames, indexer.readyBytes)
    return {
      frames: frames.length,
      offsets: [...frames.map(frame => frame.offset), indexer.readyBytes],
    }
  }).pipe(
    Effect.scoped,
    Effect.catchTag('PlatformError', error =>
      Effect.fail(
        new FilmError({ videoId: options.videoId, message: error.message }),
      ),
    ),
  )

/**
 * Whether NVENC works on `gpu` with the film's settings: one small frame
 * encoded. False sends films to libx264.
 */
export const nvencWorks = (
  ffmpeg: string,
  settings: FilmSettings,
): Effect.Effect<boolean, never, ChildProcessSpawner.ChildProcessSpawner> =>
  Effect.gen(function* () {
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const args = [
      '-nostdin',
      '-hide_banner',
      '-loglevel',
      'error',
      '-f',
      'lavfi',
      '-i',
      'color=c=black:s=256x144:r=30',
      '-frames:v',
      '2',
      '-c:v',
      'h264_nvenc',
      '-gpu',
      String(settings.encodeGpu),
      '-profile:v',
      'high',
      '-f',
      'null',
      '-',
    ]
    const handle = yield* spawner.spawn(
      ChildProcess.make('bash', [
        '-c',
        `export CUDA_DEVICE_ORDER=PCI_BUS_ID\nexec ${[ffmpeg, ...args].map(shellQuote).join(' ')}`,
      ]),
    )
    const [, code] = yield* Effect.all(
      [Stream.runDrain(handle.stderr), handle.exitCode],
      { concurrency: 'unbounded' },
    )
    return code === 0
  }).pipe(
    Effect.scoped,
    Effect.timeoutOption(Duration.seconds(20)),
    Effect.map(Option.getOrElse(() => false)),
    Effect.orElseSucceed(() => false),
  )
