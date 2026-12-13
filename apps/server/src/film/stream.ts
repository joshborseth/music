/*
 * The frame index of a raw H.264 stream (Annex B), worked out as the bytes
 * come from the encoder, so a film can be served while it is still being
 * made. The encoder writes an access unit delimiter (NAL type 9) before
 * every frame, so a frame starts at each delimiter's start code and ends
 * where the next begins; a frame is complete once the next delimiter (or
 * the end of the stream) is seen. A start code can't appear inside a NAL
 * (emulation prevention), so `00 00 01` is always one; a zero byte before
 * it is the four-byte form's, and belongs to the frame.
 */

const NAL_IDR = 5
const NAL_SPS = 7
const NAL_PPS = 8
const NAL_AUD = 9

/** One frame in the stream: where it starts, and whether it is a keyframe. */
export interface IndexedFrame {
  readonly offset: number
  /** An IDR slice, with its SPS and PPS before it: decoding can start here. */
  readonly isKey: boolean
}

/** Indexes an Annex B stream pushed to it in chunks of any size. */
export class AnnexBIndexer {
  /** The complete frames, in order. */
  readonly frames: Array<IndexedFrame> = []
  /** Bytes pushed so far. */
  private length = 0
  /** The last bytes of the previous chunk, for a start code split across two. */
  private tail = new Uint8Array(0)
  /** The frame being read: its start, and what NALs it has had. */
  private open:
    | { offset: number; idr: boolean; sps: boolean; pps: boolean }
    | undefined = undefined
  /** NALs before the first delimiter (none, from a good encoder). */
  private stray = 0

  /** Where the last complete frame ends: the bytes a reader may have. */
  get readyBytes(): number {
    return this.open?.offset ?? this.length
  }

  push(chunk: Uint8Array): void {
    const carried = this.tail.length
    const bytes = new Uint8Array(carried + chunk.length)
    bytes.set(this.tail, 0)
    bytes.set(chunk, carried)
    const base = this.length - carried
    // A NAL header byte at `at`: its start code is the three bytes before.
    for (let at = 3; at < bytes.length; at++) {
      if (bytes[at - 1] !== 1 || bytes[at - 2] !== 0 || bytes[at - 3] !== 0) {
        continue
      }
      // Seen already, at the end of the last chunk.
      if (at < carried) continue
      const nalType = (bytes[at] ?? 0) & 0x1f
      const zeroByte = at >= 4 && bytes[at - 4] === 0 ? 1 : 0
      this.nal(nalType, base + at - 3 - zeroByte)
    }
    this.length += chunk.length
    this.tail = bytes.slice(Math.max(0, bytes.length - 4))
  }

  /** The stream has ended: its last frame is complete. */
  finish(): void {
    this.close(this.length)
  }

  /** NALs that came before any delimiter. */
  get strayNals(): number {
    return this.stray
  }

  private nal(nalType: number, offset: number): void {
    if (nalType === NAL_AUD) {
      this.close(offset)
      this.open = { offset, idr: false, sps: false, pps: false }
      return
    }
    const frame = this.open
    if (frame === undefined) {
      this.stray++
      return
    }
    if (nalType === NAL_IDR) frame.idr = true
    else if (nalType === NAL_SPS) frame.sps = true
    else if (nalType === NAL_PPS) frame.pps = true
  }

  private close(end: number): void {
    const frame = this.open
    if (frame === undefined || end <= frame.offset) return
    this.frames.push({
      offset: frame.offset,
      isKey: frame.idr && frame.sps && frame.pps,
    })
    this.open = undefined
  }
}

/**
 * Why a film's frames can't be played the TV's way (decoding from any
 * whole second): a frame `keyframeEvery` apart from the first that is not
 * a keyframe with its parameter sets. None when every one is.
 */
export const keyframeProblem = (
  frames: ReadonlyArray<IndexedFrame>,
  keyframeEvery: number,
): string | null => {
  for (let index = 0; index < frames.length; index += keyframeEvery) {
    if (frames[index]?.isKey !== true) {
      return `frame ${index} is not a keyframe with its SPS and PPS`
    }
  }
  return null
}
