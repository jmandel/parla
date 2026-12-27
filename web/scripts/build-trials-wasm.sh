#!/usr/bin/env bash
# Builds the engine of the Trials page into web/src/trials/engine/pkg (not in git). Needs the same tools as build-wasm.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
want=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' crates/praatrs-trials-wasm/Cargo.toml)
have=$(wasm-bindgen --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen $want is needed, but $have is installed: cargo install wasm-bindgen-cli --version $want" >&2
  exit 1
fi
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --locked --target wasm32-unknown-unknown -p praatrs-trials-wasm
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
pkg=web/src/trials/engine/pkg
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir $pkg "$target/wasm32-unknown-unknown/release/praatrs_trials_wasm.wasm"
bun build web/src/trials/engine/worker.ts --target browser --minify --outfile $pkg/worker.bundle.js
echo "praatrs_trials_wasm_bg.wasm: $(gzip -9c $pkg/praatrs_trials_wasm_bg.wasm | wc -c) bytes gzipped"
