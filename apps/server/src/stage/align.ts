import { Effect, Stream } from 'effect'
import { ChildProcess, ChildProcessSpawner } from 'effect/process'

/*
 * Where a music video's song sits against the song itself. A video often
 * opens with a scene of its own before the music, or cuts the song short,
 * so its picture can only play in time with the song once its offset is
 * known. Both soundtracks become onset envelopes (how sharply the sound
 * rises, a hundred times a second), and the lag where they agree best is
 * the offset. A video whose best agreement is weak doesn't carry the song
 * as released (a live take, a remix, a long film): its picture is cut to
 * the beat instead of played in time.
 */

/** Samples a second that both soundtracks are decoded at. */
export const ALIGN_RATE = 8000
/** Envelope values a second. */
export const ENVELOPE_RATE = 100
/** The farthest apart a video and its song are looked for, in seconds. */
export const MAX_LAG_SECONDS = 30
/** How well the envelopes must agree (a correlation, 0 to 1) to play in time. */
export const SYNC_SCORE = 0.35

/** How sharply the sound rises at each step, normalized to mean 0 and spread 1. */
export const onsetEnvelope = (
  samples: Float32Array,
  rate: number = ALIGN_RATE,
): Float32Array => {
  const hop = Math.max(1, Math.round(rate / ENVELOPE_RATE))
  const steps = Math.floor(samples.length / hop)
  const envelope = new Float32Array(steps)
  let previous = 0
  for (let step = 0; step < steps; step++) {
    let energy = 0
    for (let i = step * hop; i < (step + 1) * hop; i++) {
      const sample = samples[i] ?? 0
      energy += sample * sample
    }
    const level = Math.log(Math.sqrt(energy / hop) + 1e-4)
    envelope[step] = step === 0 ? 0 : Math.max(0, level - previous)
    previous = level
  }
  let mean = 0
  for (const value of envelope) mean += value
  mean /= Math.max(1, steps)
  let spread = 0
  for (const value of envelope) spread += (value - mean) ** 2
  spread = Math.sqrt(spread / Math.max(1, steps)) || 1
  for (let i = 0; i < steps; i++) {
    envelope[i] = ((envelope[i] ?? 0) - mean) / spread
  }
  return envelope
}

/** Where the video's soundtrack matches the song's best. */
export interface Alignment {
  /** Seconds to add to the song's time to get the video's. */
  readonly offsetSeconds: number
  /** How well they agree there: their correlation, 0 to 1. */
  readonly score: number
}

/**
 * The lag, within `maxLagSeconds`, where `video`'s envelope agrees best
 * with `song`'s: video time = song time + offset.
 */
export const align = (
  video: Float32Array,
  song: Float32Array,
  maxLagSeconds: number = MAX_LAG_SECONDS,
): Alignment => {
  const maxLag = Math.round(maxLagSeconds * ENVELOPE_RATE)
  let best = { lag: 0, score: -Infinity }
  for (let lag = -maxLag; lag <= maxLag; lag++) {
    // Song step n against video step n + lag, over the steps both have.
    const from = Math.max(0, -lag)
    const to = Math.min(song.length, video.length - lag)
    if (to - from < ENVELOPE_RATE * 10) continue
    let sum = 0
    for (let n = from; n < to; n++) {
      sum += (song[n] ?? 0) * (video[n + lag] ?? 0)
    }
    const score = sum / (to - from)
    if (score > best.score) best = { lag, score }
  }
  return {
    offsetSeconds: best.lag / ENVELOPE_RATE,
    score: Number.isFinite(best.score) ? Math.max(0, best.score) : 0,
  }
}

/** A file's soundtrack, mono, at `ALIGN_RATE`, through ffmpeg. */
export const soundtrack = (
  ffmpeg: string,
  file: string,
): Effect.Effect<
  Float32Array,
  string,
  ChildProcessSpawner.ChildProcessSpawner
> =>
  Effect.gen(function* () {
    const spawner = yield* ChildProcessSpawner.ChildProcessSpawner
    const handle = yield* spawner.spawn(
      ChildProcess.make('nice', [
        '-n',
        '15',
        ffmpeg,
        '-nostdin',
        '-hide_banner',
        '-loglevel',
        'error',
        '-i',
        file,
        '-vn',
        '-ac',
        '1',
        '-ar',
        String(ALIGN_RATE),
        '-f',
        'f32le',
        'pipe:1',
      ]),
    )
    const [chunks, log, exitCode] = yield* Effect.all(
      [
        Stream.runCollect(handle.stdout),
        Stream.mkString(Stream.decodeText(handle.stderr)),
        handle.exitCode,
      ],
      { concurrency: 'unbounded' },
    )
    if (exitCode !== 0) {
      return yield* Effect.fail(
        `ffmpeg exited ${exitCode}: ${log.trim().slice(-300)}`,
      )
    }
    const total = chunks.reduce((sum, chunk) => sum + chunk.byteLength, 0)
    const bytes = new Uint8Array(total - (total % 4))
    let at = 0
    for (const chunk of chunks) {
      const piece = chunk.subarray(0, Math.max(0, bytes.length - at))
      bytes.set(piece, at)
      at += piece.byteLength
    }
    return new Float32Array(bytes.buffer)
  }).pipe(
    Effect.scoped,
    Effect.catchTag('PlatformError', error => Effect.fail(error.message)),
  )
