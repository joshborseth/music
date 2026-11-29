import * as ort from 'onnxruntime-node'

import { SAMPLE_RATE, separateVocals } from './separate.ts'
import { BINS, makeStft } from './stft.ts'
import { pitchTrack, pitchTrackText } from './track.ts'

/*
 * Separates one song's vocals, in a process of its own: the server starts
 * it under `nice`, so the model's couple of gigabytes and minutes of CPU
 * never touch the server's own process, and are all given back when it
 * ends.
 *
 *   bun runner.ts <model.onnx> <song file> <out dir> <ffmpeg>
 *
 * ffmpeg decodes the song; the model takes its vocals out, chunk by chunk;
 * the instrumental is the song minus the vocals. Both are written to the
 * out dir as AAC (`instrumental.m4a`, `vocals.m4a`), which the TV plays
 * like any song, with the vocals' pitch track (`pitch.json`, `track.ts`)
 * for the chart. Each chunk done prints `progress <done> <total>` on
 * stderr, for the TV's progress bar.
 */

/** Songs longer than this are cut here: a long mix would take an hour. */
const MAX_SECONDS = 15 * 60
const INSTRUMENTAL_BITRATE = '192k'
const VOCALS_BITRATE = '128k'

const [modelPath, songPath, outDir, ffmpeg = 'ffmpeg'] = process.argv.slice(2)
if (modelPath === undefined || songPath === undefined || outDir === undefined) {
  console.error(
    'Usage: bun runner.ts <model.onnx> <song file> <out dir> [ffmpeg]',
  )
  process.exit(2)
}

const fail = (message: string): never => {
  console.error(message)
  process.exit(1)
}

/** The song as interleaved stereo float samples at the model's rate. */
const decode = async (path: string): Promise<Float32Array> => {
  const child = Bun.spawn(
    [
      ffmpeg,
      '-nostdin',
      '-v',
      'error',
      '-t',
      String(MAX_SECONDS),
      '-i',
      path,
      '-f',
      'f32le',
      '-ac',
      '2',
      '-ar',
      String(SAMPLE_RATE),
      '-',
    ],
    { stdout: 'pipe', stderr: 'pipe' },
  )
  const [bytes, log, code] = await Promise.all([
    new Response(child.stdout).arrayBuffer(),
    new Response(child.stderr).text(),
    child.exited,
  ])
  if (code !== 0)
    fail(`ffmpeg could not decode the song: ${log.trim().slice(-300)}`)
  return new Float32Array(bytes, 0, Math.floor(bytes.byteLength / 4))
}

/** Writes stereo samples to `path` as AAC in MP4, ready to play while it loads. */
const encode = async (
  left: Float32Array,
  right: Float32Array,
  bitrate: string,
  path: string,
): Promise<void> => {
  const child = Bun.spawn(
    [
      ffmpeg,
      '-nostdin',
      '-v',
      'error',
      '-y',
      '-f',
      'f32le',
      '-ac',
      '2',
      '-ar',
      String(SAMPLE_RATE),
      '-i',
      '-',
      '-c:a',
      'aac',
      '-b:a',
      bitrate,
      '-movflags',
      '+faststart',
      path,
    ],
    { stdin: 'pipe', stderr: 'pipe' },
  )
  // Interleaved, a second at a time, so no second copy of the song is made.
  const block = new Float32Array(SAMPLE_RATE * 2)
  for (let start = 0; start < left.length; start += SAMPLE_RATE) {
    const count = Math.min(SAMPLE_RATE, left.length - start)
    for (let i = 0; i < count; i++) {
      block[2 * i] = left[start + i] ?? 0
      block[2 * i + 1] = right[start + i] ?? 0
    }
    child.stdin.write(block.subarray(0, 2 * count))
    await child.stdin.flush()
  }
  await child.stdin.end()
  const [log, code] = await Promise.all([
    new Response(child.stderr).text(),
    child.exited,
  ])
  if (code !== 0)
    fail(`ffmpeg could not encode ${path}: ${log.trim().slice(-300)}`)
}

const interleaved = await decode(songPath)
const length = Math.floor(interleaved.length / 2)
if (length < SAMPLE_RATE) fail('The song is under a second long')
const song = { left: new Float32Array(length), right: new Float32Array(length) }
for (let i = 0; i < length; i++) {
  song.left[i] = interleaved[2 * i] ?? 0
  song.right[i] = interleaved[2 * i + 1] ?? 0
}

const session = await ort.InferenceSession.create(modelPath, {
  // Four threads: more measured no faster on this box, and leave it room.
  intraOpNumThreads: 4,
  interOpNumThreads: 1,
  // Without the arena and memory patterns the process peaks about a
  // gigabyte lower (2.4 GB), at no measurable cost in speed.
  enableCpuMemArena: false,
  enableMemPattern: false,
  graphOptimizationLevel: 'all',
})

const vocals = await separateVocals(
  song,
  makeStft(),
  async (wave, spectrogram, frames) => {
    const outputs = await session.run({
      mix: new ort.Tensor('float32', wave, [1, 2, wave.length / 2]),
      mag: new ort.Tensor('float32', spectrogram, [1, 4, BINS, frames]),
    })
    const spec = outputs['spec']?.data
    const time = outputs['wave']?.data
    if (!(spec instanceof Float32Array) || !(time instanceof Float32Array)) {
      return fail('The model answered no vocals')
    }
    return { spectrogram: spec, wave: time }
  },
  (done, total) => console.error(`progress ${done} ${total}`),
)
await session.release()
await Bun.write(
  `${outDir}/pitch.json`,
  pitchTrackText(pitchTrack(vocals.left, vocals.right, SAMPLE_RATE)),
)

// The song minus its vocals, written over the song's own buffers.
for (let i = 0; i < length; i++) {
  song.left[i] = (song.left[i] ?? 0) - (vocals.left[i] ?? 0)
  song.right[i] = (song.right[i] ?? 0) - (vocals.right[i] ?? 0)
}
await encode(
  song.left,
  song.right,
  INSTRUMENTAL_BITRATE,
  `${outDir}/instrumental.m4a`,
)
await encode(vocals.left, vocals.right, VOCALS_BITRATE, `${outDir}/vocals.m4a`)
