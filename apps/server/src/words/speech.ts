/*
 * What is sung when, letter by letter: wav2vec 2.0 (Apache-2.0, trained on
 * read English) hears 16 kHz samples and answers, fifty times a second, with
 * how likely each letter is.
 */

export const SPEECH_RATE = 16_000
/** Samples in one frame of the answer, and frames in a second. */
export const FRAME = 320
export const FRAMES_A_SECOND = SPEECH_RATE / FRAME
/** The model's letters, by their place in its answer. */
export const LETTERS = "....|ETAONIHSRDLUMWCFGYPBVK'XJQZ"
export const LETTER_COUNT = LETTERS.length
/** No letter, or the one before held; and the gap between two words. */
export const BLANK = 0
export const GAP = 4
export const FIRST_LETTER = 5

/** The song is heard this many frames at a time, with some on either side. */
const CHUNK = 16 * FRAMES_A_SECOND
const CONTEXT = 2 * FRAMES_A_SECOND
/** The least the model answers to. */
const SHORTEST = 800
const UNHEARD = -20

/** Runs the model: `LETTER_COUNT` scores for each frame it heard. */
export type HearLetters = (samples: Float32Array) => Promise<Float32Array>

/** Samples to no mean and one deviation, as the model was trained. */
export const normalized = (samples: Float32Array): Float32Array => {
  let mean = 0
  for (const sample of samples) mean += sample
  mean /= samples.length
  let variance = 0
  for (const sample of samples) variance += (sample - mean) ** 2
  const deviation = Math.sqrt(variance / samples.length) + 1e-7
  return samples.map(sample => (sample - mean) / deviation)
}

/** The log of each letter's chance in each frame, `LETTER_COUNT` a frame. */
export const hearSong = async (
  voice: Float32Array,
  hear: HearLetters,
): Promise<Float32Array> => {
  const frames = Math.ceil(voice.length / FRAME)
  const heard = new Float32Array(frames * LETTER_COUNT).fill(UNHEARD)
  // A stretch that isn't heard is silence.
  for (let frame = 0; frame < frames; frame++) {
    heard[frame * LETTER_COUNT + BLANK] = 0
  }
  for (let start = 0; start < frames; start += CHUNK) {
    const from = Math.max(0, start - CONTEXT)
    const to = Math.min(frames, start + CHUNK + CONTEXT)
    const samples = voice.subarray(from * FRAME, to * FRAME + FRAME / 4)
    if (samples.length < SHORTEST || samples.every(sample => sample === 0)) {
      continue
    }
    const scores = await hear(normalized(samples))
    const answered = Math.floor(scores.length / LETTER_COUNT)
    const end = Math.min(frames, start + CHUNK, from + answered)
    for (let frame = start; frame < end; frame++) {
      const row = scores.subarray(
        (frame - from) * LETTER_COUNT,
        (frame - from + 1) * LETTER_COUNT,
      )
      const highest = row.reduce((a, b) => Math.max(a, b), -Infinity)
      const sum = row.reduce((a, b) => a + Math.exp(b - highest), 0)
      const total = highest + Math.log(sum)
      row.forEach((score, letter) => {
        heard[frame * LETTER_COUNT + letter] = score - total
      })
    }
  }
  return heard
}
