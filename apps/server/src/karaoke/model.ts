import { Effect } from 'effect'

import { ModelError, fileSha256 } from '../depth/model.ts'

/*
 * The separation model: the vocals specialist of HT-Demucs fine-tuned
 * (Meta's Demucs v4, MIT for both its code and its weights), exported to
 * ONNX on this box by `scripts/export-karaoke-model.sh`, with the STFT left
 * outside it (`stft.ts`). Nobody hosts this export, so it is not
 * downloaded: the script writes it to the models directory, and the export
 * comes out byte for byte the same each time from the versions it pins, so
 * its hash is checked here before the first use.
 */

export const KARAOKE_MODEL = {
  fileName: 'htdemucs-ft-vocals.onnx',
  sha256: 'c0c8b7e5062d0499a66fc7775836a8a29a7109ea04f5980a03bce683a7adaafb',
  bytes: 174_264_961,
} as const

/** The model at `path`, when it is there and its hash is right. */
export const checkKaraokeModel = (
  path: string,
  sha256: string = KARAOKE_MODEL.sha256,
): Effect.Effect<string, ModelError> =>
  Effect.gen(function* () {
    const exists = yield* Effect.promise(() => Bun.file(path).exists())
    if (!exists) {
      return yield* new ModelError({
        message: `No separation model at ${path}: run scripts/export-karaoke-model.sh`,
      })
    }
    const hash = yield* fileSha256(path)
    if (hash !== sha256) {
      return yield* new ModelError({
        message: `The separation model at ${path} has hash ${hash}, not ${sha256}: run scripts/export-karaoke-model.sh again`,
      })
    }
    return path
  })
