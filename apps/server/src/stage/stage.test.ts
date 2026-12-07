import { describe, expect, test } from 'bun:test'
import { Option } from 'effect'

import { ALIGN_RATE, align, onsetEnvelope } from './align.ts'
import { KEYFRAME_EVERY, frameCount, indexOf, progressOf } from './render.ts'
import {
  type StageSong,
  nextToRender,
  stageFileOf,
  storedOf,
  streamPathFor,
} from './service.ts'

/** Clicks at `times` (seconds) in `seconds` of quiet noise. */
const clicks = (times: ReadonlyArray<number>, seconds: number) => {
  const samples = new Float32Array(Math.round(seconds * ALIGN_RATE))
  let noise = 1
  for (let i = 0; i < samples.length; i++) {
    noise = (noise * 16807) % 2147483647
    samples[i] = ((noise / 2147483647) * 2 - 1) * 0.001
  }
  for (const time of times) {
    const at = Math.round(time * ALIGN_RATE)
    for (let i = 0; i < 400 && at + i < samples.length; i++) {
      samples[at + i] = Math.sin(i * 0.7) * Math.exp(-i / 120)
    }
  }
  return samples
}

/** An irregular rhythm, so only one lag lines it up. */
const rhythm = (seconds: number) => {
  const times: Array<number> = []
  let time = 0.3
  let step = 0
  while (time < seconds) {
    times.push(time)
    step += 1
    time += 0.35 + ((step * 7919) % 11) * 0.04
  }
  return times
}

describe('align', () => {
  test('finds a video that starts with a scene of its own', () => {
    const song = rhythm(60)
    // The video plays 4.5 s of its own before the song starts.
    const video = clicks(
      song.map(time => time + 4.5),
      70,
    )
    const found = align(onsetEnvelope(video), onsetEnvelope(clicks(song, 60)))
    expect(found.offsetSeconds).toBeCloseTo(4.5, 1)
    expect(found.score).toBeGreaterThan(0.5)
  })

  test('finds a video that cuts the song’s start', () => {
    const song = rhythm(60)
    const video = clicks(
      song.filter(time => time >= 2).map(time => time - 2),
      58,
    )
    const found = align(onsetEnvelope(video), onsetEnvelope(clicks(song, 60)))
    expect(found.offsetSeconds).toBeCloseTo(-2, 1)
  })

  test('scores a different song low', () => {
    const song = clicks(rhythm(60), 60)
    const other = clicks(
      rhythm(80).map(time => time * 1.37 + 0.11),
      60,
    )
    expect(align(onsetEnvelope(other), onsetEnvelope(song)).score).toBeLessThan(
      0.35,
    )
  })
})

describe('the stream index', () => {
  const packets = (sizes: ReadonlyArray<number>, keyEvery = KEYFRAME_EVERY) => {
    let pos = 0
    return JSON.stringify({
      packets: sizes.map((size, index) => {
        const packet = {
          pos: String(pos),
          size: String(size),
          flags: index % keyEvery === 0 ? 'K__' : '___',
        }
        pos += size
        return packet
      }),
    })
  }
  const sizes = Array.from({ length: 65 }, (_, i) => 100 + i)
  const length = sizes.reduce((sum, size) => sum + size, 0)

  test('gives each frame’s start, then the length', () => {
    const offsets = Option.getOrThrow(indexOf(packets(sizes), length, 65))
    expect(offsets).toHaveLength(66)
    expect(offsets[0]).toBe(0)
    expect(offsets[1]).toBe(100)
    expect(offsets[65]).toBe(length)
  })

  test('refuses a stream short of frames, with gaps, or keyframes off the beat', () => {
    expect(Option.isNone(indexOf(packets(sizes), length, 66))).toBe(true)
    expect(Option.isNone(indexOf(packets(sizes), length + 1, 65))).toBe(true)
    expect(Option.isNone(indexOf(packets(sizes, 31), length, 65))).toBe(true)
  })
})

test('reads Blender’s progress', () => {
  expect(progressOf('FRAME 31/5400 0.512')).toEqual(
    Option.some({ done: 31, total: 5400 }),
  )
  expect(Option.isNone(progressOf('Fra:1 Mem:59.72M'))).toBe(true)
  expect(frameCount(185.166)).toBe(5554)
})

describe('what renders next', () => {
  const song = (videoId: string): StageSong => ({
    videoId,
    artworkUrl: `https://lh3.googleusercontent.com/${videoId}=w544-h544`,
  })

  test('the songs a TV plays soon, then the history, skipping rendered ones', () => {
    const rendered = new Set(['a', 'c'])
    const needs = (videoId: string) => !rendered.has(videoId)
    expect(
      nextToRender([song('a'), song('b')], [song('d')], needs).pipe(
        Option.map(next => next.videoId),
      ),
    ).toEqual(Option.some('b'))
    expect(
      nextToRender([song('a')], [song('c'), song('d')], needs).pipe(
        Option.map(next => next.videoId),
      ),
    ).toEqual(Option.some('d'))
    expect(Option.isNone(nextToRender([song('a')], [song('c')], needs))).toBe(
      true,
    )
  })
})

test('reads stage files', () => {
  expect(stageFileOf('abc_DEF-123.json')).toEqual(Option.some('abc_DEF-123'))
  expect(stageFileOf('abc_DEF-123.h264')).toEqual(Option.some('abc_DEF-123'))
  expect(Option.isNone(stageFileOf('work'))).toBe(true)
  const stage = {
    videoId: 'abc',
    version: 1,
    fps: 30,
    width: 1280,
    height: 720,
    keyframeEvery: 30,
    offsets: [0, 10, 20],
    streamPath: streamPathFor('abc', 1),
  }
  expect(storedOf(JSON.stringify({ version: 1, stage }))).toEqual(
    Option.some(stage),
  )
  expect(Option.isNone(storedOf('{"version":1}'))).toBe(true)
})
