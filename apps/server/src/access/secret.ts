import { Effect, FileSystem, Option, Path } from 'effect'
import { randomBytes } from 'node:crypto'

/** Shorter than this, a kept secret is taken as damaged and made again. */
const MIN_SECRET_LENGTH = 32

/**
 * A secret kept in `file`, readable only by this user, and made the first
 * time it is needed.
 */
export const keptSecret = (file: string) =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem
    const path = yield* Path.Path
    const existing = yield* fs.readFileString(file).pipe(Effect.option)
    if (
      Option.isSome(existing) &&
      existing.value.trim().length >= MIN_SECRET_LENGTH
    ) {
      return existing.value.trim()
    }
    const secret = randomBytes(48).toString('base64url')
    yield* fs.makeDirectory(path.dirname(file), { recursive: true })
    yield* fs.writeFileString(file, `${secret}\n`, { mode: 0o600 })
    return secret
  })
