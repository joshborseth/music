import {
  BLANK,
  FIRST_LETTER,
  FRAMES_A_SECOND,
  GAP,
  LETTERS,
  LETTER_COUNT,
} from './speech.ts'

/*
 * Finds each word of the lyrics in what was heard. The words are known and
 * so is about when each line starts, so this looks for the single likeliest
 * way to sing every line, letter by letter, in order and near its time
 * (a Viterbi path over the whole song), and reads each word's start off it.
 * Between lines anything goes: silence, an ad-lib nobody wrote down, or a
 * voice in the backing.
 *
 * Measured on twenty songs whose words were timed by hand (JamendoLyrics).
 * A rapped or clearly sung line lands within 0.1 s; a hard rock one often
 * doesn't. How likely the line's own letters were tells the two apart, so a
 * line carries that score, and one that isn't sure enough (`SURE`) is left
 * without word times rather than given wrong ones.
 */

export interface SungLine {
  readonly startSeconds: number
  readonly text: string
}

export interface AlignedWord {
  readonly startSeconds: number
  /** As written, with the space after it. */
  readonly text: string
}

export interface AlignedLine {
  readonly words: ReadonlyArray<AlignedWord>
  /** How sure it is: the mean log chance of its letters, 0 at best. */
  readonly score: number
}

/**
 * The least score of a line whose words are used: above it, 98 words in a
 * hundred were within 0.2 s.
 */
export const SURE = -2.2
/**
 * The least share of a song's lines that must be sure for any of its words
 * to be used. In a song that is mostly guesswork (a hard rock one, 9 lines
 * of 42), even the lines that seemed sure were off by 0.2 s or more one
 * word in four.
 */
export const SURE_SHARE = 0.4

/** A line may start this long before or after its written time. */
const REACH_SECONDS = 1
/** A line is sung for this long at most. */
const LONGEST_SECONDS = 20
/** What anything else than the lyrics costs a frame, against its best letter. */
const OTHER_COST = -3
/** The model hears a letter this much after it starts. */
const LATE_SECONDS = 0.035

const NEVER = -1e9

/**
 * The letters of a word as the model knows them, accents off. `null` when
 * the word is sung but can't be spelled in them: a number, another script.
 */
export const spelled = (word: string): ReadonlyArray<number> | null => {
  const plain = word
    .normalize('NFKD')
    .replace(/\p{M}/gu, '')
    .replace(/[‘’ʼ]/gu, "'")
    .replace(/[œŒ]/gu, 'OE')
    .replace(/[æÆ]/gu, 'AE')
    .replace(/ß/gu, 'SS')
    .replace(/[øØ]/gu, 'O')
    .toUpperCase()
  const letters: Array<number> = []
  for (const character of plain) {
    const letter = LETTERS.indexOf(character, FIRST_LETTER)
    if (letter !== -1) letters.push(letter)
    else if (/[\p{L}\p{N}]/u.test(character)) return null
  }
  // An apostrophe alone isn't sung.
  return letters.some(letter => LETTERS[letter] !== "'") ? letters : []
}

/** A line's words as written, each with the space after it. */
const wordsOf = (text: string): ReadonlyArray<string> =>
  text.trimStart().match(/\S+\s*/gu) ?? []

/** One thing that may be sounding: a letter, a pause, or anything (`Other`). */
interface State {
  readonly kind: 'Letter' | 'Held' | 'Gap' | 'Other'
  readonly letter: number
  /** The word it belongs to, -1 for none. */
  readonly word: number
  readonly from: number
  readonly to: number
}

/**
 * The lines with their words timed, as far as they were found: `null` for a
 * line without words, with a word that can't be spelled, or that has no
 * room. `heard` is `hearSong`'s answer.
 */
export const alignLines = (
  heard: Float32Array,
  lines: ReadonlyArray<SungLine>,
): ReadonlyArray<AlignedLine | null> => {
  const frames = Math.floor(heard.length / LETTER_COUNT)
  const other = (): State => ({
    kind: 'Other',
    letter: BLANK,
    word: -1,
    from: 0,
    to: frames - 1,
  })
  const states: Array<State> = [other()]
  let wordCount = 0
  // Each line's words, and which of them were given letters to find.
  const written = lines.map((line, index) => {
    const words = wordsOf(line.text).map(text => ({
      text,
      letters: spelled(text),
    }))
    if (
      words.some(word => word.letters === null) ||
      words.every(word => word.letters?.length === 0)
    ) {
      return null
    }
    const end = Math.min(
      lines[index + 1]?.startSeconds ?? Infinity,
      line.startSeconds + LONGEST_SECONDS,
    )
    const from = Math.max(
      0,
      Math.round((line.startSeconds - REACH_SECONDS) * FRAMES_A_SECOND),
    )
    const to = Math.min(
      frames - 1,
      Math.round((end + REACH_SECONDS) * FRAMES_A_SECOND),
    )
    const ids: Array<{ text: string; word: number }> = []
    let isFirst = true
    for (const { text, letters } of words) {
      if (letters === null || letters.length === 0) {
        ids.push({ text, word: -1 })
        continue
      }
      if (!isFirst)
        states.push({ kind: 'Gap', letter: GAP, word: -1, from, to })
      isFirst = false
      letters.forEach((letter, place) => {
        if (place > 0) {
          states.push({ kind: 'Held', letter: BLANK, word: -1, from, to })
        }
        states.push({ kind: 'Letter', letter, word: wordCount, from, to })
      })
      ids.push({ text, word: wordCount })
      wordCount += 1
    }
    states.push(other())
    return ids
  })
  if (wordCount === 0 || frames === 0) return lines.map(() => null)

  const path = likeliestPath(heard, frames, states)
  if (path === null) return lines.map(() => null)

  const starts = new Float64Array(wordCount).fill(-1)
  const sums = new Float64Array(wordCount)
  const counts = new Float64Array(wordCount)
  for (let frame = 0; frame < frames; frame++) {
    const state = states[path[frame] ?? 0]
    if (state === undefined || state.word === -1) continue
    const { word, letter } = state
    if ((starts[word] ?? -1) < 0) starts[word] = frame / FRAMES_A_SECOND
    sums[word] = (sums[word] ?? 0) + (heard[frame * LETTER_COUNT + letter] ?? 0)
    counts[word] = (counts[word] ?? 0) + 1
  }

  return written.map(ids => {
    if (ids === null) return null
    const found = ids.filter(({ word }) => word !== -1)
    const score =
      found.reduce(
        (sum, { word }) =>
          sum + (sums[word] ?? 0) / Math.max(1, counts[word] ?? 0),
        0,
      ) / found.length
    // A dash or an "&" goes with the word before it, or opens the line.
    let at = starts[found[0]?.word ?? 0] ?? 0
    const words = ids.map(({ text, word }) => {
      if (word !== -1) at = starts[word] ?? at
      return {
        text,
        startSeconds: Math.max(
          0,
          Math.round((at - LATE_SECONDS) * 1000) / 1000,
        ),
      }
    })
    return { words, score }
  })
}

/** The state each frame is in, on the likeliest way through them all. */
const likeliestPath = (
  heard: Float32Array,
  frames: number,
  states: ReadonlyArray<State>,
): Uint32Array | null => {
  const count = states.length
  // How far back each state was entered from, kept only for the frames it
  // may sound in.
  const offsets = new Float64Array(count)
  let room = 0
  states.forEach((state, index) => {
    offsets[index] = room
    room += Math.max(0, state.to - state.from + 1)
  })
  const back = new Uint8Array(room)

  let before = new Float64Array(count).fill(NEVER)
  let now = new Float64Array(count)
  for (let frame = 0; frame < frames; frame++) {
    const row = frame * LETTER_COUNT
    let best = NEVER
    for (let letter = FIRST_LETTER; letter < LETTER_COUNT; letter++) {
      best = Math.max(best, heard[row + letter] ?? NEVER)
    }
    const blank = heard[row + BLANK] ?? NEVER
    const gap = Math.max(blank, heard[row + GAP] ?? NEVER)
    const anything = Math.max(gap, best + OTHER_COST)
    now.fill(NEVER)
    for (let index = 0; index < count; index++) {
      const state = states[index]
      if (state === undefined || frame < state.from || frame > state.to) {
        continue
      }
      let from =
        frame === 0 ? (index < 2 ? 0 : NEVER) : (before[index] ?? NEVER)
      let steps = 0
      if (frame > 0 && index > 0) {
        const last = before[index - 1] ?? NEVER
        if (last > from) {
          from = last
          steps = 1
        }
        // A pause may be left out, except between two of the same letter.
        const pause = states[index - 1]
        const earlier = index > 1 ? states[index - 2] : undefined
        if (
          pause !== undefined &&
          earlier !== undefined &&
          pause.kind !== 'Letter' &&
          (pause.kind === 'Other' || earlier.letter !== state.letter)
        ) {
          const skipped = before[index - 2] ?? NEVER
          if (skipped > from) {
            from = skipped
            steps = 2
          }
        }
      }
      if (from <= NEVER / 2) continue
      now[index] =
        from +
        (state.kind === 'Other'
          ? anything
          : state.kind === 'Gap'
            ? gap
            : (heard[row + state.letter] ?? NEVER))
      back[(offsets[index] ?? 0) + frame - state.from] = steps
    }
    ;[before, now] = [now, before]
  }

  let index =
    (before[count - 1] ?? NEVER) >= (before[count - 2] ?? NEVER)
      ? count - 1
      : count - 2
  if ((before[index] ?? NEVER) <= NEVER / 2) return null
  const path = new Uint32Array(frames)
  for (let frame = frames - 1; frame >= 0; frame--) {
    path[frame] = index
    const state = states[index]
    if (state === undefined) return null
    index -= back[(offsets[index] ?? 0) + frame - state.from] ?? 0
  }
  return path
}
