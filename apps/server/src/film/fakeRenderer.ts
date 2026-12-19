#!/usr/bin/env bun
/*
 * A stand-in for `music-film` in the tests and by hand: it takes the same
 * arguments, checks that the inputs exist, and writes `--fps` frames a
 * second of the song (`--end` or the analysis's `durationSeconds`) as raw
 * RGBA, or NV12 with `--format nv12` (limited-range BT.709, as the real
 * one writes), a bar sweeping across a gradient, with the same progress lines on
 * stderr. Settings for the tests come through the environment:
 * `FAKE_FILM_VERSION` (what `--version` prints; unset, it fails like a
 * renderer without the flag), `FAKE_FILM_FRAME_MS` (sleep per frame),
 * `FAKE_FILM_FAIL_AT` (exit 3 at that frame), `FAKE_FILM_PID_FILE` (writes
 * its pid there).
 */
import { existsSync, writeFileSync, writeSync } from 'node:fs'

const args = process.argv.slice(2)
const env = process.env

if (args.includes('--version')) {
  const version = env['FAKE_FILM_VERSION']
  if (version === undefined || version === '') {
    process.stderr.write('film: error: unknown flag --version\n')
    process.exit(2)
  }
  process.stdout.write(`${version}\n`)
  process.exit(0)
}

const flag = (name: string): string | undefined => {
  const at = args.indexOf(`--${name}`)
  return at === -1 ? undefined : args[at + 1]
}
const fail = (message: string): never => {
  process.stderr.write(`film: error: ${message}\n`)
  process.exit(1)
}

const pcm = flag('pcm') ?? fail('needs --pcm')
const analysisPath = flag('analysis') ?? fail('needs --analysis')
for (const file of [
  pcm,
  analysisPath,
  flag('script') ?? fail('needs --script'),
  flag('cover'),
  flag('depth'),
  flag('montage'),
  flag('montage-meta'),
]) {
  if (file !== undefined && !existsSync(file)) fail(`no such file ${file}`)
}
const width = Number(flag('width') ?? 1920)
const height = Number(flag('height') ?? 1080)
const fps = Number(flag('fps') ?? 60)
const analysis: { durationSeconds: number } = JSON.parse(
  await Bun.file(analysisPath).text(),
)
const start = Number(flag('start') ?? 0)
const end = Number(flag('end') ?? analysis.durationSeconds)
const frames = Math.max(0, Math.round((end - start) * fps))
const frameMs = Number(env['FAKE_FILM_FRAME_MS'] ?? 0)
const failAt = Number(env['FAKE_FILM_FAIL_AT'] ?? -1)
const pidFile = env['FAKE_FILM_PID_FILE']
if (pidFile !== undefined) writeFileSync(pidFile, String(process.pid))

process.stderr.write(
  `film: ${width}x${height} ${fps} fps ${frames} frames gpu=fake\n`,
)

// A few frames made once and cycled, so the fake is fast at any size.
const VARIANTS = 16
const nv12 = flag('format') === 'nv12'
if (nv12 && (width % 2 !== 0 || height % 2 !== 0))
  fail('--format nv12 needs an even width and height')
/** A frame of RGBA as NV12: the Y plane, then Cb and Cr side by side. */
const toNv12 = (rgba: Uint8Array): Uint8Array => {
  const out = new Uint8Array((width * height * 3) / 2)
  const chroma = width * height
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const at = (y * width + x) * 4
      const r = (rgba[at] ?? 0) / 255
      const g = (rgba[at + 1] ?? 0) / 255
      const b = (rgba[at + 2] ?? 0) / 255
      const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b
      out[y * width + x] = Math.round(16 + 219 * luma)
      if (x % 2 === 0 && y % 2 === 0) {
        const to = chroma + (y / 2) * width + x
        out[to] = Math.round(128 + (224 * (b - luma)) / 1.8556)
        out[to + 1] = Math.round(128 + (224 * (r - luma)) / 1.5748)
      }
    }
  }
  return out
}
const variants = Array.from({ length: VARIANTS }, (_, variant) => {
  const frame = new Uint8Array(width * height * 4)
  const bar = Math.floor((variant / VARIANTS) * width)
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const at = (y * width + x) * 4
      const onBar = Math.abs(x - bar) < Math.max(2, width / 24)
      frame[at] = onBar ? 255 : Math.floor((x / width) * 200)
      frame[at + 1] = onBar ? 255 : Math.floor((y / height) * 200)
      frame[at + 2] = onBar ? 255 : 40 + variant * 8
      frame[at + 3] = 255
    }
  }
  return nv12 ? toNv12(frame) : frame
})

const started = Date.now()
for (let frame = 0; frame < frames; frame++) {
  if (frame === failAt) fail(`failing at frame ${frame} as asked`)
  const bytes = variants[frame % VARIANTS] ?? fail('no frame')
  let written = 0
  while (written < bytes.length) {
    try {
      written += writeSync(1, bytes, written, bytes.length - written)
    } catch (error) {
      // The pipe is full: wait for the reader.
      if (
        !(error instanceof Error && 'code' in error) ||
        error.code !== 'EAGAIN'
      )
        throw error
      await Bun.sleep(1)
    }
  }
  if (frameMs > 0) await Bun.sleep(frameMs)
  if ((frame + 1) % fps === 0 || frame + 1 === frames) {
    const seconds = Math.max(0.001, (Date.now() - started) / 1000)
    process.stderr.write(
      `film: frame ${frame + 1}/${frames} ${((frame + 1) / seconds).toFixed(1)} fps\n`,
    )
  }
}
