import type { ModelFile } from '../modelFile.ts'

/*
 * The two models that time a song's words. Both are small enough for the
 * CPU, and run on the ONNX runtime the covers' depth already uses.
 *
 * HTDemucs (Meta, MIT), which takes the voice out of the music: with the
 * music left in, half as many words were found. Exported by demucs-web
 * (MIT).
 *
 * wav2vec 2.0 base, fine-tuned on LibriSpeech (Meta, Apache-2.0), which
 * hears letters: the 8-bit export by Xenova. The three times larger one
 * placed words no better.
 */
export const VOCALS_MODEL = {
  name: 'vocals model',
  fileName: 'htdemucs-embedded.onnx',
  url: 'https://huggingface.co/timcsy/demucs-web-onnx/resolve/92e33df61cfc9eb820272aaa62d2ef6dcf4d950d/htdemucs_embedded.onnx',
  sha256: 'e5e425c17683f163a472462eb5f5a4ffcd11c31858d57fbd0833b012d8b88077',
} as const satisfies ModelFile & { fileName: string }

export const SPEECH_MODEL = {
  name: 'speech model',
  fileName: 'wav2vec2-base-960h-int8.onnx',
  url: 'https://huggingface.co/Xenova/wav2vec2-base-960h/resolve/a19f851b3d42865797e410752b4c570c871e4825/onnx/model_quantized.onnx',
  sha256: 'cd5040c147381580ed73258143dd8e0c28e800a09e74ee42ee2b3e8cb4d760a3',
} as const satisfies ModelFile & { fileName: string }
