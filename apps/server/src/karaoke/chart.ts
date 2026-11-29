import type { Tv } from '@music/shared'

import type { PitchTrack } from './track.ts'

/*
 * A song's karaoke chart, from its vocals' pitch track (`track.ts`) and its
 * timed lyrics:
 *
 * - Notes: the voiced frames (pitched, and loud enough to be the singer
 *   rather than what the separation left behind), smoothed, and cut where
 *   the voice stops or holds a new pitch for a few frames, so vibrato and
 *   slides stay one note. Each note's pitch is the median of its frames.
 * - Words: LRCLIB times most songs line by line only, so each line's words
 *   are spread over the singing inside the line, each word given sung time
 *   by its syllables, and snapped onto a note's start when one is near. A
 *   line timed word by word keeps its times.
 */

/** Frames quieter than this share of the vocals' loud frames are silence. */
const GATE_SHARE = 0.08
/** A voice silent this long ends its note. */
const GAP_SECONDS = 0.06
/** A new pitch held this long starts a new note. */
const CHANGE_SECONDS = 0.04
/** Semitones from a note's pitch that count as a new one. */
const CHANGE_SEMITONES = 0.8
/** Notes shorter than this are dropped: a breath, a consonant. */
const MIN_NOTE_SECONDS = 0.08
/** Two notes this close in pitch and time are one. */
const MERGE_SEMITONES = 0.5
const MERGE_GAP_SECONDS = 0.07
/** A note this short, an octave off both its neighbors, is the tracker's slip. */
const OCTAVE_SLIP_SECONDS = 0.25
/** Singing may start this much before its line's time in LRCLIB. */
const LINE_LEAD_SECONDS = 0.3
/** A word snaps onto a note's start this near. */
const SNAP_SECONDS = 0.15
/** The shortest a word may be. */
const MIN_WORD_SECONDS = 0.08
/** A line with no singing found gets this long a syllable. */
const UNSUNG_SYLLABLE_SECONDS = 0.3
/** The last line runs at most this long. */
const LAST_LINE_SECONDS = 12

const median = (values: ReadonlyArray<number>): number => {
  const sorted = [...values].sort((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return sorted.length % 2 === 1
    ? (sorted[middle] ?? 0)
    : ((sorted[middle - 1] ?? 0) + (sorted[middle] ?? 0)) / 2
}

/** The value `share` of the way up `values`, each counted `weights` times. */
const weightedQuantile = (
  values: ReadonlyArray<number>,
  weights: ReadonlyArray<number>,
  share: number,
): number => {
  const order = values
    .map((_, i) => i)
    .sort((a, b) => (values[a] ?? 0) - (values[b] ?? 0))
  const total = weights.reduce((sum, weight) => sum + weight, 0)
  let seen = 0
  for (const i of order) {
    seen += weights[i] ?? 0
    if (seen >= share * total) return values[i] ?? 0
  }
  return values[order.at(-1) ?? 0] ?? 0
}

/** Which frames the singer is singing in. */
export const voicedFrames = (track: PitchTrack): Uint8Array => {
  const loud = Array.from(track.rms).sort((a, b) => a - b)
  const reference = loud[Math.floor(loud.length * 0.95)] ?? 0
  const gate = Math.max(GATE_SHARE * reference, 1e-4)
  return Uint8Array.from(track.midi, (midi, t) =>
    !Number.isNaN(midi) && (track.rms[t] ?? 0) >= gate ? 1 : 0,
  )
}

/** The song's notes, from its pitch track. */
export const notesOf = (track: PitchTrack): Array<Tv.TvKaraokeNote> => {
  const rate = track.frameRate
  const voiced = voicedFrames(track)
  const frames = track.midi.length
  // Each voiced frame's pitch, the median of the voiced frames around it.
  const smooth = new Float32Array(frames).fill(Number.NaN)
  for (let t = 0; t < frames; t++) {
    if (voiced[t] !== 1) continue
    const around: Array<number> = []
    for (let k = Math.max(0, t - 2); k <= Math.min(frames - 1, t + 2); k++) {
      if (voiced[k] === 1) around.push(track.midi[k] ?? 0)
    }
    smooth[t] = median(around)
  }

  const gapFrames = Math.round(GAP_SECONDS * rate)
  const changeFrames = Math.max(1, Math.round(CHANGE_SECONDS * rate))
  const raw: Array<{ start: number; end: number; values: Array<number> }> = []
  let current: { start: number; end: number; values: Array<number> } | null =
    null
  let pending: Array<{ t: number; midi: number }> = []
  let silent = 0
  const close = () => {
    if (current !== null) raw.push(current)
    current = null
  }
  for (let t = 0; t < frames; t++) {
    const midi = smooth[t] ?? Number.NaN
    if (Number.isNaN(midi)) {
      silent++
      if (silent > gapFrames) {
        close()
        pending = []
      }
      continue
    }
    silent = 0
    if (current === null) {
      current = { start: t, end: t + 1, values: [midi] }
      continue
    }
    const note: { start: number; end: number; values: Array<number> } = current
    const held = median(note.values.slice(-15))
    if (Math.abs(midi - held) > CHANGE_SEMITONES) {
      pending.push({ t, midi })
      if (pending.length >= changeFrames) {
        const first = pending[0]?.t ?? t
        close()
        current = {
          start: first,
          end: t + 1,
          values: pending.map(frame => frame.midi),
        }
        pending = []
      }
      continue
    }
    for (const frame of pending) note.values.push(frame.midi)
    pending = []
    note.values.push(midi)
    note.end = t + 1
  }
  close()

  const kept: Array<Tv.TvKaraokeNote> = []
  for (const note of raw) {
    const startSeconds = note.start / rate
    const endSeconds = note.end / rate
    if (endSeconds - startSeconds < MIN_NOTE_SECONDS) continue
    kept.push({ startSeconds, endSeconds, midi: median(note.values) })
  }
  return mergeNotes(fixOctaveSlips(kept))
}

/** Joins notes that follow each other closely at about the same pitch. */
export const mergeNotes = (
  notes: ReadonlyArray<Tv.TvKaraokeNote>,
): Array<Tv.TvKaraokeNote> => {
  const merged: Array<Tv.TvKaraokeNote> = []
  for (const note of notes) {
    const last = merged.at(-1)
    if (
      last !== undefined &&
      Math.abs(last.midi - note.midi) < MERGE_SEMITONES &&
      note.startSeconds - last.endSeconds < MERGE_GAP_SECONDS
    ) {
      const lastLength = last.endSeconds - last.startSeconds
      const length = note.endSeconds - note.startSeconds
      merged[merged.length - 1] = {
        startSeconds: last.startSeconds,
        endSeconds: note.endSeconds,
        midi:
          (last.midi * lastLength + note.midi * length) / (lastLength + length),
      }
      continue
    }
    merged.push(note)
  }
  return merged
}

/**
 * Moves a short note that leaps about an octave from both its neighbors
 * back by that octave: YIN now and then locks onto twice or half the period
 * for a moment, and nobody sings an octave up for a tenth of a second.
 */
export const fixOctaveSlips = (
  notes: ReadonlyArray<Tv.TvKaraokeNote>,
): Array<Tv.TvKaraokeNote> =>
  notes.map((note, i) => {
    const before = notes[i - 1]
    const after = notes[i + 1]
    if (
      before === undefined ||
      after === undefined ||
      note.endSeconds - note.startSeconds > OCTAVE_SLIP_SECONDS
    ) {
      return note
    }
    for (const octave of [12, -12]) {
      const moved = note.midi - octave
      if (
        Math.abs(note.midi - before.midi) > 9 &&
        Math.abs(note.midi - after.midi) > 9 &&
        Math.min(Math.abs(moved - before.midi), Math.abs(moved - after.midi)) <=
          4
      ) {
        return { ...note, midi: moved }
      }
    }
    return note
  })

/**
 * How far the notes sit from concert pitch, in semitones, -0.5 to 0.5: the
 * mean of their pitches' fractions, around the circle, weighted by length.
 */
export const tuningOf = (notes: ReadonlyArray<Tv.TvKaraokeNote>): number => {
  let sine = 0
  let cosine = 0
  for (const note of notes) {
    const weight = note.endSeconds - note.startSeconds
    const angle = 2 * Math.PI * (note.midi - Math.round(note.midi))
    sine += weight * Math.sin(angle)
    cosine += weight * Math.cos(angle)
  }
  return sine === 0 && cosine === 0
    ? 0
    : Math.atan2(sine, cosine) / (2 * Math.PI)
}

/** Syllables in a word, roughly: its groups of vowels, at least one. */
export const syllablesOf = (word: string): number =>
  Math.max(
    1,
    word.match(/[aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿ]+/giu)?.length ?? 0,
  )

interface Span {
  readonly start: number
  readonly end: number
}

/** The time `into` seconds into the singing `spans` hold. */
const timeInto = (spans: ReadonlyArray<Span>, into: number): number => {
  let left = into
  for (const span of spans) {
    const length = span.end - span.start
    if (left <= length) return span.start + left
    left -= length
  }
  return spans.at(-1)?.end ?? 0
}

/** One line's words, timed over the notes sung between `start` and `end`. */
export const timeWords = (
  texts: ReadonlyArray<string>,
  start: number,
  end: number,
  notes: ReadonlyArray<Tv.TvKaraokeNote>,
): Array<Tv.TvKaraokeWord> => {
  if (texts.length === 0) return []
  const from = start - LINE_LEAD_SECONDS
  const spans: Array<Span> = notes
    .filter(note => note.endSeconds > from && note.startSeconds < end)
    .map(note => ({
      start: Math.max(from, note.startSeconds),
      end: Math.min(end, note.endSeconds),
    }))
  const syllables = texts.map(syllablesOf)
  const total = syllables.reduce((sum, count) => sum + count, 0)
  let starts: Array<number>
  let lineEnd: number
  if (spans.length === 0) {
    const each = Math.min(UNSUNG_SYLLABLE_SECONDS, (end - start) / total)
    let at = start
    starts = syllables.map(count => {
      const wordStart = at
      at += count * each
      return wordStart
    })
    lineEnd = at
  } else {
    const sung = spans.reduce((sum, span) => sum + span.end - span.start, 0)
    const onsets = spans.map(span => span.start)
    let before = 0
    starts = syllables.map(count => {
      const target = timeInto(spans, (before / total) * sung)
      before += count
      const nearest = onsets.reduce(
        (best, onset) =>
          Math.abs(onset - target) < Math.abs(best - target) ? onset : best,
        Number.POSITIVE_INFINITY,
      )
      return Math.abs(nearest - target) <= SNAP_SECONDS ? nearest : target
    })
    lineEnd = spans.at(-1)?.end ?? end
  }
  // Each word at least a little after the one before, and inside the line.
  for (let i = 1; i < starts.length; i++) {
    starts[i] = Math.max(
      starts[i] ?? 0,
      (starts[i - 1] ?? 0) + MIN_WORD_SECONDS,
    )
  }
  lineEnd = Math.max(lineEnd, (starts.at(-1) ?? start) + MIN_WORD_SECONDS)
  return texts.map((text, i) => ({
    startSeconds: starts[i] ?? start,
    endSeconds: starts[i + 1] ?? lineEnd,
    text,
  }))
}

/** The lyrics' lines, each timed word by word. */
export const linesOf = (
  lyricLines: ReadonlyArray<Tv.TvLyricLine>,
  notes: ReadonlyArray<Tv.TvKaraokeNote>,
  durationSeconds: number,
): Array<Tv.TvKaraokeLine> => {
  const lines: Array<Tv.TvKaraokeLine> = []
  lyricLines.forEach((line, index) => {
    const next = lyricLines[index + 1]
    const end =
      next?.startSeconds ??
      Math.min(durationSeconds, line.startSeconds + LAST_LINE_SECONDS)
    let words: Array<Tv.TvKaraokeWord>
    const timed = line.words.filter(word => word.text.trim() !== '')
    if (timed.length > 0) {
      const lastSung = notes
        .filter(
          note =>
            note.startSeconds < end && note.endSeconds > line.startSeconds,
        )
        .at(-1)?.endSeconds
      const lineEnd = Math.min(
        end,
        Math.max(lastSung ?? 0, (timed.at(-1)?.startSeconds ?? 0) + 0.5),
      )
      words = timed.map((word, i) => ({
        startSeconds: word.startSeconds,
        endSeconds: timed[i + 1]?.startSeconds ?? lineEnd,
        text: word.text.trim(),
      }))
    } else {
      const texts = line.text.split(/\s+/u).filter(text => text !== '')
      words = timeWords(texts, line.startSeconds, end, notes)
    }
    const first = words[0]
    const last = words.at(-1)
    if (first === undefined || last === undefined) return
    lines.push({
      startSeconds: first.startSeconds,
      endSeconds: last.endSeconds,
      words,
    })
  })
  return lines
}

/** The chart of a song: its notes, and its lines when it has timed lyrics. */
export const chartOf = (
  videoId: string,
  track: PitchTrack,
  lyricLines: ReadonlyArray<Tv.TvLyricLine> | null,
): Tv.TvKaraokeChart => {
  const notes = notesOf(track)
  const durationSeconds = track.midi.length / track.frameRate
  const lengths = notes.map(note => note.endSeconds - note.startSeconds)
  const pitches = notes.map(note => note.midi)
  return {
    videoId,
    tuning: tuningOf(notes),
    low: notes.length > 0 ? weightedQuantile(pitches, lengths, 0.03) : 48,
    high: notes.length > 0 ? weightedQuantile(pitches, lengths, 0.97) : 72,
    notes,
    lines:
      lyricLines === null ? [] : linesOf(lyricLines, notes, durationSeconds),
  }
}
