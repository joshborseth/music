import { makeFourier } from './fourier.ts'

/*
 * Takes the voice out of a song with HTDemucs (MIT): the model is given
 * just under eight seconds at a time, as samples and as a spectrum, and
 * answers with each part of the music both ways, which add up. Only the
 * voice is kept, in mono. After demucs-web (MIT, github.com/timcsy/demucs-web),
 * whose ONNX export of the model leaves the transforms to its user; the
 * frames here are laid out as the model was trained on them.
 */

export const SAMPLE_RATE = 44_100
/** Samples the model takes at once: 7.8 seconds. */
export const SEGMENT = 343_980
const FFT_SIZE = 4096
const HOP = 1024
export const BINS = FFT_SIZE / 2
export const FRAMES = Math.ceil(SEGMENT / HOP)
/** How far before the segment its first frame starts. */
const LEAD = (HOP / 2) * 3
/** Segments overlap by a quarter, and are faded into each other. */
export const STRIDE = Math.floor(SEGMENT * 0.75)
/** The model answers with drums, bass, the rest, and the voice. */
const VOICE = 3
/** A Hann window's squares, a quarter apart, add up to this everywhere. */
const OVERLAP_SUM = 1.5

const window = Float64Array.from(
  { length: FFT_SIZE },
  (_, i) => 0.5 * (1 - Math.cos((2 * Math.PI * i) / FFT_SIZE)),
)
const fourier = makeFourier(FFT_SIZE)
const scale = Math.sqrt(FFT_SIZE)

/** A segment as the model reads it. */
export interface ModelInput {
  /** Left, then right: `2 × SEGMENT`. */
  readonly samples: Float32Array
  /**
   * Left's real and imaginary parts, then right's: `4 × BINS × FRAMES`,
   * without the highest bin.
   */
  readonly spectrum: Float32Array
}

/** The sample at `index`, the segment mirrored at both ends. */
const mirrored = (index: number) =>
  index < 0 ? -index : index >= SEGMENT ? 2 * SEGMENT - 2 - index : index

/** `samples`: `2 × SEGMENT`, left then right, silent past the song's end. */
export const modelInput = (samples: Float32Array): ModelInput => {
  const spectrum = new Float32Array(4 * BINS * FRAMES)
  const part = BINS * FRAMES
  const re = new Float64Array(FFT_SIZE)
  const im = new Float64Array(FFT_SIZE)
  for (let frame = 0; frame < FRAMES; frame++) {
    const start = frame * HOP - LEAD
    // Both channels in one transform: left as the real part, right as the
    // imaginary one.
    for (let i = 0; i < FFT_SIZE; i++) {
      const at = mirrored(start + i)
      const weight = window[i] ?? 0
      re[i] = (samples[at] ?? 0) * weight
      im[i] = (samples[SEGMENT + at] ?? 0) * weight
    }
    fourier.forward(re, im)
    for (let bin = 0; bin < BINS; bin++) {
      const opposite = (FFT_SIZE - bin) % FFT_SIZE
      const ar = re[bin] ?? 0
      const ai = im[bin] ?? 0
      const br = re[opposite] ?? 0
      const bi = im[opposite] ?? 0
      const at = bin * FRAMES + frame
      spectrum[at] = (ar + br) / 2 / scale
      spectrum[part + at] = (ai - bi) / 2 / scale
      spectrum[2 * part + at] = (ai + bi) / 2 / scale
      spectrum[3 * part + at] = (br - ar) / 2 / scale
    }
  }
  return { samples, spectrum }
}

/**
 * The voice in mono, from what the model answered: `samples` is `4 parts ×
 * 2 × SEGMENT`, `spectrum` `4 parts × 4 × BINS × FRAMES`.
 */
export const voiceOf = (
  samples: Float32Array,
  spectrum: Float32Array,
): Float32Array => {
  const voice = new Float32Array(SEGMENT)
  const left = VOICE * 2 * SEGMENT
  for (let i = 0; i < SEGMENT; i++) {
    voice[i] =
      ((samples[left + i] ?? 0) + (samples[left + SEGMENT + i] ?? 0)) / 2
  }
  const part = BINS * FRAMES
  const from = VOICE * 4 * part
  const re = new Float64Array(FFT_SIZE)
  const im = new Float64Array(FFT_SIZE)
  for (let frame = 0; frame < FRAMES; frame++) {
    re[BINS] = 0
    im[BINS] = 0
    for (let bin = 0; bin < BINS; bin++) {
      const at = from + bin * FRAMES + frame
      const real = ((spectrum[at] ?? 0) + (spectrum[2 * part + at] ?? 0)) / 2
      const imaginary =
        ((spectrum[part + at] ?? 0) + (spectrum[3 * part + at] ?? 0)) / 2
      re[bin] = real
      im[bin] = bin === 0 ? 0 : imaginary
      if (bin > 0) {
        re[FFT_SIZE - bin] = real
        im[FFT_SIZE - bin] = -imaginary
      }
    }
    fourier.inverse(re, im)
    const start = frame * HOP - LEAD
    for (let i = 0; i < FFT_SIZE; i++) {
      const at = start + i
      if (at < 0 || at >= SEGMENT) continue
      voice[at] =
        (voice[at] ?? 0) +
        ((re[i] ?? 0) * (window[i] ?? 0) * scale) / OVERLAP_SUM
    }
  }
  return voice
}

/** Runs the model on one segment. */
export type RunModel = (input: ModelInput) => Promise<{
  readonly samples: Float32Array
  readonly spectrum: Float32Array
}>

/**
 * The voice of a song (`stereo`: left and right, interleaved), in mono.
 * Stretches where `isSung` says nobody sings are left silent, unheard.
 */
export const voiceOfSong = async (
  stereo: Float32Array,
  isSung: (from: number, to: number) => boolean,
  run: RunModel,
): Promise<Float32Array> => {
  const total = Math.floor(stereo.length / 2)
  const voice = new Float32Array(total)
  const weights = new Float32Array(total)
  for (let start = 0; start < total; start += STRIDE) {
    const length = Math.min(SEGMENT, total - start)
    if (!isSung(start / SAMPLE_RATE, (start + length) / SAMPLE_RATE)) continue
    const samples = new Float32Array(2 * SEGMENT)
    for (let i = 0; i < length; i++) {
      samples[i] = stereo[2 * (start + i)] ?? 0
      samples[SEGMENT + i] = stereo[2 * (start + i) + 1] ?? 0
    }
    const answer = await run(modelInput(samples))
    const segment = voiceOf(answer.samples, answer.spectrum)
    for (let i = 0; i < length; i++) {
      const weight = Math.min(1, i / (STRIDE / 2), (length - i) / (STRIDE / 2))
      const at = start + i
      voice[at] = (voice[at] ?? 0) + (segment[i] ?? 0) * weight
      weights[at] = (weights[at] ?? 0) + weight
    }
  }
  for (let i = 0; i < total; i++) {
    const weight = weights[i] ?? 0
    if (weight > 0) voice[i] = (voice[i] ?? 0) / weight
  }
  return voice
}
