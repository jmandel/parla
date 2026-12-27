#!/usr/bin/env bash
# Builds what finding the words needs into web/src/engine/transcribe/pkg (not in git): the recogniser in Rust and its weights,
# which are fetched once and kept in SPEECH_WEIGHTS (standard: ~/.cache/parla-speech). Needs what build-wasm.sh needs.
set -euo pipefail
cd "$(dirname "$0")/../.."
pkg=web/src/engine/transcribe/pkg
store=${SPEECH_WEIGHTS:-$HOME/.cache/parla-speech}
rm -rf $pkg
mkdir -p $pkg "$store"

fetch() { # name on the site, sha256, address
  local file=$store/$2
  if ! [ -f "$file" ]; then
    curl -sSfL --retry 3 -o "$file.part" "$3"
    echo "$2  $file.part" | sha256sum --check --quiet
    mv "$file.part" "$file"
  fi
  echo "$2  $file" | sha256sum --check --quiet
  cp "$file" "$pkg/$1.gz"
}
from=https://huggingface.co/TelegramMessenger/TinyASR/resolve/7a22af6ecb5b28aab96afb92be6b528b079a4d7d/models
fetch en.weights 5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53 $from/en-ru-uk.tzf.gz
fetch detector.weights 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13 $from/silero_vad.onnx.gz

target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --locked --target wasm32-unknown-unknown -p parla-transcribe
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir $pkg \
  "$target/wasm32-unknown-unknown/release/parla_transcribe.wasm"
bun web/scripts/pack-transcribe.ts $pkg
wc -c $pkg/*.gz
