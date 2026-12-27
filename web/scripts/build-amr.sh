#!/usr/bin/env bash
# Builds the decoder for AMR, a format of phones' recorders, into web/src/audio/amr/pkg (not in git). Needs WASI_SDK, as
# build-align.sh does.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${WASI_SDK:?set it to a folder with wasi-sdk 35: web/scripts/get-wasi-sdk.sh <folder>}"
pkg=web/src/audio/amr/pkg
rm -rf $pkg
mkdir -p $pkg
source=third_party/opencore-amr
base=$source/opencore/codecs_v2/audio/gsm_amr
common=(--target=wasm32-wasip1 -std=c++11 -O2 -fwrapv -w -fno-exceptions -fno-rtti -I$source -I$source/oscl -I$base/common/dec/include)
objects=$(mktemp -d)
trap 'rm -rf "$objects"' EXIT
# Narrow and wide band have headers of the same name, so each is compiled with its own.
build() { # folder of objects, files, --, flags
  mkdir -p "$objects/$1"
  local to=$objects/$1 files=()
  shift
  while [ "$1" != -- ]; do files+=("$1"); shift; done
  shift
  for f in "${files[@]}"; do "$WASI_SDK/bin/clang++" "${common[@]}" "$@" -c "$f" -o "$to/$(basename "$f" .cpp).o"; done
}
build narrow $source/amrnb/wrapper.cpp $base/amr_nb/dec/src/*.cpp $base/amr_nb/common/src/*.cpp -- -DDISABLE_AMRNB_ENCODER -I$base/amr_nb/enc/src \
  -I$base/amr_nb/dec/src -I$base/amr_nb/common/include -I$base/amr_nb/dec/include
build wide $source/amrwb/wrapper.cpp $base/amr_wb/dec/src/*.cpp -- -I$source/amrwb -I$base/amr_wb/dec/src -I$base/amr_wb/dec/include
build own $source/parla.cpp --
"$WASI_SDK/bin/clang++" --target=wasm32-wasip1 -mexec-model=reactor -nostdlib++ "$objects"/*/*.o -Wl,--gc-sections,--strip-all \
  -Wl,--export=parla_alloc,--export=parla_samples,--export=parla_decode -o $pkg/amr.wasm
gzip -9nc $pkg/amr.wasm > $pkg/amr.wasm.gz
wc -c $pkg/*
