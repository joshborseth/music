import type { ModelFile } from '../modelFile.ts'

/*
 * The depth model's weights: Depth Anything V2 Small (Apache-2.0; the
 * larger ones are not licensed for commercial use), exported to ONNX by
 * onnx-community.
 *
 * The half-precision export: half the size of the full one (50 MB), and on
 * album art its depth matches the full one's to within 2 levels of 255
 * (mean 0.1). The 8-bit quantized one is a little smaller still, but greys
 * out the far parts of a cover.
 */

const REVISION = '4472b7362082ad9968fee890ca0f1e5aca36b93d'

export const MODEL = {
  name: 'depth model',
  fileName: 'depth-anything-v2-small-fp16.onnx',
  url: `https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/${REVISION}/onnx/model_fp16.onnx`,
  sha256: '2df6223f206b5164e21f664ace61dabeb9bb6a49b8b5a3e00510b4807d0f5b04',
  bytes: 49_642_442,
} as const satisfies ModelFile & { fileName: string; bytes: number }
