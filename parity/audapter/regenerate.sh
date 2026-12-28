#!/usr/bin/env bash
# Runs Audapter's own formant tracker over the recordings here. Needs git, a C++ compiler and the network.
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
git clone -q https://github.com/shanqing-cai/audapter_mex.git "$work/audapter"
git -C "$work/audapter" checkout -q f547196
# The tracker calls nothing of Matlab but this.
printf '#pragma once\n#include <cstdio>\ninline void mexErrMsgTxt(const char *s) { fputs(s, stderr); }\ninline int mexPrintf(const char *, ...) { return 0; }\n' > "$work/mex.h"
source=$work/audapter/TransShiftMex
g++ -std=c++17 -O2 -fpermissive -w -include cstring -include limits -I"$work" -I"$source" original.cpp "$source/lpc_formant.cpp" "$source/DSPF.cpp" -o "$work/original"
run() { "$work/original" "$1.wav" "$3" "$4" "$5" "$6" > "$1_$2.txt"; }
run woman standard 11 30 675 1392
run woman order_13 13 30 675 1392
run woman no_liftering 11 0 675 1392
run man standard 13 50 591 1314
run man order_17 17 50 591 1314
