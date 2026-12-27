#!/usr/bin/env bash
# Builds the engine into web/src/engine/pkg (not in git). Needs Rust with the wasm32-unknown-unknown
# target, wasm-bindgen-cli in the version that crates/parla-wasm/Cargo.toml names, and Bun.
set -euo pipefail
cd "$(dirname "$0")/../.."
want=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' crates/parla-wasm/Cargo.toml)
have=$(wasm-bindgen --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
  echo "wasm-bindgen $want is needed, but $have is installed: cargo install wasm-bindgen-cli --version $want" >&2
  exit 1
fi
# SIMD: Safari 16.4, Firefox 89, Chrome 91 or later.
export RUSTFLAGS="-C target-feature=+simd128"
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
pkg=web/src/engine/pkg
# Separately, so that the engine does not get the decoders.
for crate in parla-wasm parla-decode; do
  cargo build --release --locked --target wasm32-unknown-unknown -p $crate
  wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir $pkg \
    "$target/wasm32-unknown-unknown/release/${crate/-/_}.wasm"
done
# 90 kB that nothing in the app needs: see `exact` in crates/parla-core/src/spectrum.rs.
if grep -q FftPlanner "$target/wasm32-unknown-unknown/release/parla_wasm.wasm"; then
  echo "The engine has the general Fourier transform again. Which call brought it in?" >&2
  exit 1
fi
bun build web/src/engine/worker.ts --target browser --minify --outfile $pkg/worker.bundle.js
for wasm in $pkg/*_bg.wasm; do
  echo "$(basename $wasm): $(gzip -9c $wasm | wc -c) bytes gzipped"
done
