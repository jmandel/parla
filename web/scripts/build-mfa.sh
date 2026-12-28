#!/usr/bin/env bash
# Builds what the Montreal Forced Aligner's method needs into web/src/engine/mfa/pkg (not in git): the aligner in Rust, and MFA's
# English model and dictionary in a packed form. The published files (99 MB) are fetched once and kept in MFA_MODELS (standard:
# ~/.cache/parla-mfa). Needs what build-wasm.sh needs, unzip, and build-align.sh to have run, for eSpeak NG.
set -euo pipefail
cd "$(dirname "$0")/../.."
pkg=web/src/engine/mfa/pkg
store=${MFA_MODELS:-$HOME/.cache/parla-mfa}
rm -rf $pkg
mkdir -p $pkg "$store"

fetch() { # name, sha256, address
  local file=$store/$1
  if ! [ -f "$file" ]; then
    curl -sSfL --retry 3 -o "$file.part" "$3"
    echo "$2  $file.part" | sha256sum --check --quiet
    mv "$file.part" "$file"
  fi
  echo "$2  $file" | sha256sum --check --quiet
}
from=https://github.com/MontrealCorpusTools/mfa-models/releases/download
fetch english_us_arpa.zip d35ce271ded357d833d2f4b8d1041dc3748b9538567ba13f2c697f4e4126711b $from/acoustic-english_us_arpa-v3.0.0/english_us_arpa.zip
fetch english_us_arpa.dict e8c6c7b036ae2b7c78d2768b8dc6b1f9359175b842956d00b48c53c9c332e6b0 $from/dictionary-english_us_arpa-v3.0.0/english_us_arpa.dict

model=$(mktemp -d -p "$store")
trap 'rm -rf "$model"' EXIT
unzip -q -j "$store/english_us_arpa.zip" '*/final.alimdl' '*/tree' '*/lda.mat' '*/phones.txt' -d "$model"
cargo run --release --locked -p parla-mfa --bin pack-mfa -- "$model" "$store/english_us_arpa.dict" $pkg

target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
RUSTFLAGS="-C target-feature=+simd128" cargo build --release --locked --target wasm32-unknown-unknown -p parla-mfa --lib
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir $pkg \
  "$target/wasm32-unknown-unknown/release/parla_mfa.wasm"
bun web/scripts/pack-mfa.ts $pkg
wc -c $pkg/*.gz
