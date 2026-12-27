#!/usr/bin/env bash
# Builds Praat with the commands of its PitchEditor (pitch_editor.cpp) from the objects of a finished build, see
# ../README.md. Usage: PRAAT_SRC=<praat source folder, built with PRAAT_GRAPHICS=barren> build.sh <program to write>
set -euo pipefail
: "${PRAAT_SRC:?set PRAAT_SRC to the folder in which Praat was built}"
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath "${1:?name the program to write}")
cd "$PRAAT_SRC"
g++ -std=c++17 -DUNIX -Dlinux -D_FILE_OFFSET_BITS=64 -DNO_GRAPHICS -O3 -pthread \
  -I kar -I melder -I sys -I fon -I dwsys -I stat -c -o "$out.o" "$here/pitch_editor.cpp"
# Praat's own command for linking, with this main program.
make -n PRAAT_GRAPHICS=barren PRAAT_AUDIO=none 2>/dev/null \
  | sed -n '/^g++ -o praat_barren/,/[^\\]$/p' \
  | sed "s#-o praat_barren main/main_Praat.o#-o $out $out.o#" | bash
rm "$out.o"
