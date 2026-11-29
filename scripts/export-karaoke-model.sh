#!/usr/bin/env bash
# Exports the karaoke separation model (apps/server/src/karaoke/model.ts):
# the vocals specialist of HT-Demucs fine-tuned, as ONNX, into the server's
# models directory. Run it once on the box the server runs on; the server
# finds the model there and checks its hash before the first use.
#
#   scripts/export-karaoke-model.sh
#
# PyTorch and Demucs are only needed for the export, so they go in a
# throwaway Python environment under ~/.cache/music/karaoke-export (on this
# box, the big HDD), deleted afterwards along with the downloaded weights.
# The versions are pinned, so the export comes out byte for byte the same
# as the hash the server expects.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
models_dir="${KARAOKE_MODELS_DIR:-$HOME/.local/share/music/models}"
work="${KARAOKE_EXPORT_DIR:-$HOME/.cache/music/karaoke-export}"
model="$models_dir/htdemucs-ft-vocals.onnx"
expected="$(sed -n "s/^ *sha256: '\([0-9a-f]\{64\}\)',$/\1/p" "$repo/apps/server/src/karaoke/model.ts")"

if [[ -f "$model" ]] && [[ "$(sha256sum "$model" | cut -d' ' -f1)" == "$expected" ]]; then
  echo "The karaoke model is already at $model."
  exit 0
fi

mkdir -p "$work" "$models_dir"
trap 'rm -rf "$work"' EXIT
export UV_CACHE_DIR="$work/uv-cache" HF_HOME="$work/huggingface" TORCH_HOME="$work/torch"

uv venv --quiet --python 3.12 "$work/venv"
uv pip install --quiet --python "$work/venv/bin/python" --torch-backend cpu \
  torch==2.15.0 torchaudio==2.11.1 demucs==4.1.0 einops==0.8.2 \
  onnx==1.23.2 onnxscript==0.7.2 onnxruntime==1.32.0 numpy==2.5.5
"$work/venv/bin/python" -I "$repo/scripts/karaoke/export.py" "$work/model.onnx"

actual="$(sha256sum "$work/model.onnx" | cut -d' ' -f1)"
if [[ "$actual" != "$expected" ]]; then
  echo "The export's hash is $actual, not $expected (apps/server/src/karaoke/model.ts)." >&2
  echo "If the pinned versions changed on purpose, update KARAOKE_MODEL there." >&2
  exit 1
fi
mv "$work/model.onnx" "$model"
echo "Exported the karaoke model to $model."
