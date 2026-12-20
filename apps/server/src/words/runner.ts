import * as ort from 'onnxruntime-node'

import { type SungLine, alignLines } from './align.ts'
import { SPEECH_RATE, hearSong } from './speech.ts'
import {
  BINS,
  FRAMES,
  type RunModel,
  SAMPLE_RATE,
  SEGMENT,
  voiceOfSong,
} from './vocals.ts'

/*
 * Times a song's words, in a process of its own, like the covers' depth
 * (`depth/runner.ts`): the server starts it under `nice`, so its gigabytes
 * and minutes of CPU never touch the server's own process, and are all
 * given back the moment it ends.
 *
 *   bun runner.ts <vocals.onnx> <speech.onnx> <ffmpeg> <song> <threads>
 *     < the lines, as JSON: [{ startSeconds, text }]
 *     > each line's words and score, or null, as JSON (`align.ts`)
 */

const [vocalsPath, speechPath, ffmpeg, song, threads] = process.argv.slice(2)
if (
  vocalsPath === undefined ||
  speechPath === undefined ||
  ffmpeg === undefined ||
  song === undefined
) {
  console.error(
    'Usage: bun runner.ts <vocals.onnx> <speech.onnx> <ffmpeg> <song> [threads]',
  )
  process.exit(2)
}

const lines: ReadonlyArray<SungLine> = await Bun.stdin.json()

/** Samples through ffmpeg, as 32-bit floats. */
const samplesFrom = async (
  args: ReadonlyArray<string>,
  input?: Float32Array<ArrayBuffer>,
): Promise<Float32Array<ArrayBuffer>> => {
  const decoder = Bun.spawn(
    [ffmpeg, '-nostdin', '-v', 'error', ...args, '-f', 'f32le', '-'],
    {
      stdin: input === undefined ? 'ignore' : new Blob([input]),
      stdout: 'pipe',
      stderr: 'inherit',
    },
  )
  const bytes = await new Response(decoder.stdout).arrayBuffer()
  const code = await decoder.exited
  if (code !== 0) throw new Error(`ffmpeg exited ${code}`)
  return new Float32Array(bytes, 0, Math.floor(bytes.byteLength / 4))
}

const open = async (path: string) => {
  const session = await ort.InferenceSession.create(path, {
    intraOpNumThreads: Number(threads ?? 4),
    interOpNumThreads: 1,
    // Without the arena and its plans the process peaks far lower.
    enableCpuMemArena: false,
    enableMemPattern: false,
    graphOptimizationLevel: 'all',
  })
  return {
    run: async (...inputs: ReadonlyArray<ort.Tensor>) => {
      const answer = await session.run(
        Object.fromEntries(
          session.inputNames.map((name, index) => {
            const tensor = inputs[index]
            if (tensor === undefined) throw new Error(`No input for ${name}`)
            return [name, tensor]
          }),
        ),
      )
      return Object.values(answer)
    },
    close: () => session.release(),
  }
}

const floats = (tensor: ort.Tensor | undefined): Float32Array => {
  if (tensor === undefined || !(tensor.data instanceof Float32Array)) {
    throw new Error('The model answered nothing')
  }
  return tensor.data
}

/** Whether a line may be sung in a stretch of the song. */
const isSung = (from: number, to: number) =>
  lines.some((line, index) => {
    const end = lines[index + 1]?.startSeconds ?? Infinity
    return line.text !== '' && line.startSeconds - 1 < to && end + 1 > from
  })

const separator = await open(vocalsPath)
const runSeparator: RunModel = async input => {
  const answer = await separator.run(
    new ort.Tensor('float32', input.samples, [1, 2, SEGMENT]),
    new ort.Tensor('float32', input.spectrum, [1, 4, BINS, FRAMES]),
  )
  return {
    samples: floats(answer.find(tensor => tensor.dims.length === 4)),
    spectrum: floats(answer.find(tensor => tensor.dims.length === 5)),
  }
}
const stereo = await samplesFrom([
  '-i',
  song,
  '-vn',
  '-ac',
  '2',
  '-ar',
  `${SAMPLE_RATE}`,
])
const voice = await voiceOfSong(stereo, isSung, runSeparator)
await separator.close()

const speech = await open(speechPath)
const heard = await hearSong(
  await samplesFrom(
    [
      ...['-f', 'f32le', '-ar', `${SAMPLE_RATE}`, '-ac', '1', '-i', 'pipe:0'],
      ...['-ar', `${SPEECH_RATE}`],
    ],
    new Float32Array(voice),
  ),
  async samples =>
    floats(
      (
        await speech.run(
          new ort.Tensor('float32', samples, [1, samples.length]),
        )
      )[0],
    ),
)
await speech.close()

await Bun.write(Bun.stdout, JSON.stringify(alignLines(heard, lines)))
