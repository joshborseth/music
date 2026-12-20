import { Duration, Effect, Exit, Schema } from 'effect'
import { rename, rm } from 'node:fs/promises'

/*
 * The weights of the models this server runs: each downloaded once, at a
 * pinned revision, into the server's data directory, and checked against
 * its hash before every first use, so a cut-off download or a changed file
 * is never run.
 */

/** A model's file: where it comes from, and what it must be. */
export interface ModelFile {
  /** Names it in messages, after "the". */
  readonly name: string
  readonly url: string
  readonly sha256: string
  readonly downloadTimeout?: Duration.Input
}

/** The longest a model's download may take: 180 MB at 2.4 Mbit/s. */
export const DOWNLOAD_TIMEOUT = Duration.minutes(10)

export class ModelError extends Schema.TaggedError<ModelError>()('ModelError', {
  message: Schema.String,
}) {}

/** The SHA-256 of the file at `path`, as hex, read in chunks. */
export const fileSha256 = (path: string): Effect.Effect<string, ModelError> =>
  Effect.tryPromise({
    try: async () => {
      const hasher = new Bun.CryptoHasher('sha256')
      for await (const chunk of Bun.file(path).stream()) hasher.update(chunk)
      return hasher.digest('hex')
    },
    catch: error => new ModelError({ message: `Reading ${path}: ${error}` }),
  })

const exists = (path: string) => Effect.promise(() => Bun.file(path).exists())

const remove = (path: string) =>
  Effect.tryPromise({
    try: () => rm(path, { force: true }),
    catch: error => new ModelError({ message: `Removing ${path}: ${error}` }),
  })

/**
 * Downloads a model to `path`, through a `.part` file that only becomes
 * `path` once its hash is right. One that fails, takes too
 * long, or is interrupted leaves no `.part` file behind.
 */
export const download = (
  model: ModelFile,
  path: string,
): Effect.Effect<void, ModelError> => {
  const { name, sha256, downloadTimeout: timeout = DOWNLOAD_TIMEOUT } = model
  const part = `${path}.part`
  return Effect.gen(function* () {
    yield* Effect.tryPromise({
      try: async signal => {
        const response = await fetch(model.url, { signal })
        if (!response.ok) throw new Error(`HTTP ${response.status}`)
        await Bun.write(part, response)
      },
      catch: error =>
        new ModelError({ message: `Downloading the ${name}: ${error}` }),
    }).pipe(
      Effect.timeoutOrElse({
        duration: timeout,
        orElse: () =>
          Effect.fail(
            new ModelError({
              message: `Downloading the ${name} took over ${Duration.format(Duration.fromInputUnsafe(timeout))}`,
            }),
          ),
      }),
    )
    const hash = yield* fileSha256(part)
    if (hash !== sha256) {
      return yield* new ModelError({
        message: `The downloaded ${name}'s hash is ${hash}, not ${sha256}`,
      })
    }
    yield* Effect.tryPromise({
      try: () => rename(part, path),
      catch: error =>
        new ModelError({ message: `Keeping the model: ${error}` }),
    })
  }).pipe(
    Effect.onExit(exit =>
      Exit.isFailure(exit) ? Effect.ignore(remove(part)) : Effect.void,
    ),
  )
}

/**
 * The model at `path`, checked: downloaded first when it is missing and
 * `mayDownload`, and downloaded again when its hash is wrong (a file cut
 * off or changed). Fails when it can't be had. The caller decides how
 * often to ask, so a model that keeps failing is not downloaded over and
 * over.
 */
export const ensureModel = (
  path: string,
  mayDownload: boolean,
  model: ModelFile,
): Effect.Effect<string, ModelError> =>
  Effect.gen(function* () {
    const fetchModel = Effect.gen(function* () {
      yield* Effect.logInfo(`Downloading the ${model.name}`, model.url)
      yield* download(model, path)
      return path
    })
    if (!(yield* exists(path))) {
      if (!mayDownload) {
        return yield* new ModelError({ message: `No ${model.name} at ${path}` })
      }
      return yield* fetchModel
    }
    const hash = yield* fileSha256(path)
    if (hash === model.sha256) return path
    const wrong = `The ${model.name} at ${path} has hash ${hash}, not ${model.sha256}`
    if (!mayDownload) return yield* new ModelError({ message: wrong })
    yield* Effect.logWarning(`${wrong}: downloading it again`)
    yield* remove(path)
    return yield* fetchModel
  })
