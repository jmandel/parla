#!/usr/bin/env bash
# Builds what aligning a text needs into web/src/engine/align/pkg (not in git): the aligner in Rust, the synthesiser
# eSpeak NG in C++, and its data. Needs what build-wasm.sh needs, and WASI_SDK, a folder with wasi-sdk 35
# (get-wasi-sdk.sh).
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${WASI_SDK:?set it to a folder with wasi-sdk 35: web/scripts/get-wasi-sdk.sh <folder>}"
grep -q '^35\.' "$WASI_SDK/VERSION" || { echo "wasi-sdk 35 is needed" >&2; exit 1; }
pkg=web/src/engine/align/pkg
rm -rf $pkg
mkdir -p $pkg

target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --locked --target wasm32-unknown-unknown -p parla-align
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir $pkg \
  "$target/wasm32-unknown-unknown/release/parla_align.wasm"

# No multiplication and addition with a single rounding, since Praat's own program has none.
source=third_party/espeak-ng
"$WASI_SDK/bin/clang++" --target=wasm32-wasip1 -mexec-model=reactor -std=c++17 -O2 -flto -w -ffp-contract=off \
  -fno-exceptions -fno-rtti -nostdlib++ -Dfopen=parla_no_file -I$source/src -I$source/glue \
  $source/src/*.cpp $source/glue/*.cpp -Wl,--gc-sections,--strip-all,-z,stack-size=262144 -o $pkg/espeak.wasm

bun web/scripts/pack-align.ts $source/data $pkg
wc -c $pkg/*.gz
