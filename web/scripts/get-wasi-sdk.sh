#!/usr/bin/env bash
# Downloads the compiler and C library for build-align.sh into a new folder, for Linux on x86-64. About 200 MB, 560 MB unpacked.
# For other systems see https://github.com/WebAssembly/wasi-sdk/releases/tag/wasi-sdk-35.
set -euo pipefail
folder=${1:?usage: get-wasi-sdk.sh <folder>}
sha256=92848e3c1e3ba924d88489232ab916af7e7ff143ae9dd5f0e437ee0ba4e88d72
mkdir -p "$folder"
archive=$folder/download.tar.gz
curl -sSfL --retry 3 -o "$archive" \
  https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-35/wasi-sdk-35.0-x86_64-linux.tar.gz
echo "$sha256  $archive" | sha256sum --check --quiet
tar xzf "$archive" -C "$folder" --strip-components=1
rm "$archive"
