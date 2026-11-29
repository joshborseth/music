import { Pitch } from '@music/shared'
import type { Karaoke } from '@music/shared'

/*
 * The phone as the singer's mic: what it hears, every 30 ms or so, turned
 * into a reading of their pitch and how loud they are. The microphone's
 * samples are brought down to about 16 kHz first (a voice's pitch lies far
 * below that), which makes YIN several times cheaper on the phone.
 *
 * Nobody amplifies the singer, so the phone also hears the TV. A reading
 * only counts as singing when it is well above the room's level (the
 * quieter end of the last few seconds, between the singer's breaths), and
 * clearly pitched.
 */

const TARGET_RATE = 16_000
/** Readings the room's level is judged from: about the last five seconds. */
const FLOOR_READINGS = 150
/** The room's level: this share of the way up the recent readings. */
const FLOOR_SHARE = 0.15
/** Singing is at least this many times the floor, and at least `MIN_LEVEL`. */
const ABOVE_FLOOR = 3
const MIN_LEVEL = 0.008

export interface Reading {
  readonly midi: number | null
  /** 0 to 1, for a meter. */
  readonly level: number
}

export interface Listener {
  /** The rate the analyser's buffer must hold at least `samplesNeeded` of. */
  readonly samplesNeeded: number
  /** A reading from the latest samples (the end of `buffer`). */
  readonly listen: (buffer: Float32Array) => Reading
}

export const makeListener = (sampleRate: number): Listener => {
  const factor = Math.max(1, Math.round(sampleRate / TARGET_RATE))
  const tracker = Pitch.makePitchTracker(sampleRate / factor)
  const reduced = new Float32Array(tracker.span)
  const samplesNeeded = tracker.span * factor
  const recent: Array<number> = []
  const roomLevel = () => {
    if (recent.length === 0) return 0
    const sorted = [...recent].sort((a, b) => a - b)
    return sorted[Math.floor(sorted.length * FLOOR_SHARE)] ?? 0
  }

  const listen = (buffer: Float32Array): Reading => {
    const start = buffer.length - samplesNeeded
    if (start < 0) return { midi: null, level: 0 }
    let energy = 0
    for (let i = 0; i < reduced.length; i++) {
      let sum = 0
      for (let k = 0; k < factor; k++)
        sum += buffer[start + i * factor + k] ?? 0
      const sample = sum / factor
      reduced[i] = sample
      energy += sample * sample
    }
    const rms = Math.sqrt(energy / reduced.length)
    const level = Math.min(1, rms * 8)
    const loudEnough = rms >= Math.max(MIN_LEVEL, roomLevel() * ABOVE_FLOOR)
    recent.push(rms)
    if (recent.length > FLOOR_READINGS) recent.shift()
    if (!loudEnough) return { midi: null, level }
    const { midi } = tracker.estimate(reduced, 0)
    return {
      midi: Number.isNaN(midi) ? null : Math.round(midi * 100) / 100,
      level,
    }
  }

  return { samplesNeeded, listen }
}

/** Readings waiting to be sent, each stamped with when it was heard. */
export interface Batch {
  readonly add: (reading: Reading, at: number) => void
  /** The readings as samples for a message sent at `now`, emptied. */
  readonly take: (now: number) => Array<Karaoke.MicSample>
}

export const makeBatch = (): Batch => {
  let readings: Array<{ readonly reading: Reading; readonly at: number }> = []
  return {
    add: (reading, at) => {
      readings.push({ reading, at })
      // A socket that can't send for a while keeps only the last few seconds.
      if (readings.length > 100) readings = readings.slice(-100)
    },
    take: now => {
      const samples = readings.map(({ reading, at }): Karaoke.MicSample => [
        Math.max(0, Math.round(now - at)),
        reading.midi,
        Math.round(reading.level * 100) / 100,
      ])
      readings = []
      return samples
    },
  }
}

const NOTE_NAMES = [
  'C',
  'C♯',
  'D',
  'D♯',
  'E',
  'F',
  'F♯',
  'G',
  'G♯',
  'A',
  'A♯',
  'B',
]

/** A pitch as the phone shows it: "A4". */
export const noteName = (midi: number): string => {
  const nearest = Math.round(midi)
  return `${NOTE_NAMES[((nearest % 12) + 12) % 12] ?? ''}${Math.floor(nearest / 12) - 1}`
}
