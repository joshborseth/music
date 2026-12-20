/*
 * A complex FFT, forward and back, in place. The analysis has its own
 * (`analysis/fft.ts`), which only answers with a real signal's power; taking
 * a voice out of a song needs the spectrum itself, and the way back.
 */

export interface Fourier {
  readonly size: number
  /** `real + i·imaginary` into its spectrum, unscaled. */
  readonly forward: (real: Float64Array, imaginary: Float64Array) => void
  /** A spectrum back into its signal, so that `forward` then this is nothing. */
  readonly inverse: (real: Float64Array, imaginary: Float64Array) => void
}

export const makeFourier = (size: number): Fourier => {
  if (size < 2 || (size & (size - 1)) !== 0) {
    throw new RangeError(`FFT size must be a power of two, got ${size}`)
  }
  const bits = Math.log2(size)
  const reversed = new Uint32Array(size)
  for (let i = 0; i < size; i++) {
    let r = 0
    for (let b = 0; b < bits; b++) r |= ((i >> b) & 1) << (bits - 1 - b)
    reversed[i] = r
  }
  const cos = new Float64Array(size / 2)
  const sin = new Float64Array(size / 2)
  for (let k = 0; k < size / 2; k++) {
    cos[k] = Math.cos((2 * Math.PI * k) / size)
    sin[k] = Math.sin((2 * Math.PI * k) / size)
  }

  const swap = (values: Float64Array, a: number, b: number) => {
    const kept = values[a] ?? 0
    values[a] = values[b] ?? 0
    values[b] = kept
  }

  const forward = (re: Float64Array, im: Float64Array): void => {
    for (let i = 0; i < size; i++) {
      const j = reversed[i] ?? 0
      if (j > i) {
        swap(re, i, j)
        swap(im, i, j)
      }
    }
    for (let length = 2; length <= size; length *= 2) {
      const step = size / length
      const half = length / 2
      for (let start = 0; start < size; start += length) {
        for (let k = 0; k < half; k++) {
          const wr = cos[k * step] ?? 0
          const wi = -(sin[k * step] ?? 0)
          const a = start + k
          const b = a + half
          const br = re[b] ?? 0
          const bi = im[b] ?? 0
          const tr = br * wr - bi * wi
          const ti = br * wi + bi * wr
          const ar = re[a] ?? 0
          const ai = im[a] ?? 0
          re[a] = ar + tr
          im[a] = ai + ti
          re[b] = ar - tr
          im[b] = ai - ti
        }
      }
    }
  }

  return {
    size,
    forward,
    inverse: (re, im) => {
      // The inverse is the forward transform with the parts changed over.
      forward(im, re)
      for (let i = 0; i < size; i++) {
        re[i] = (re[i] ?? 0) / size
        im[i] = (im[i] ?? 0) / size
      }
    },
  }
}
