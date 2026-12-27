#!/usr/bin/env bash
# Runs every scripts/measure_*.praat with Praat 7.0.04. Each script takes an audio folder and an output folder.
# --FULL-TRUST lets a script write files; it is given only to the scripts in this folder.
# With names as arguments (e.g. "pitch"), runs only those.
set -euo pipefail
cd "$(dirname "$0")"
: "${PRAAT:?set PRAAT to a Praat 7.0.04 executable}"
"$PRAAT" --version | grep -q '7\.0\.04' || { echo "need Praat 7.0.04" >&2; exit 1; }
if [ $# -eq 0 ]; then set -- $(ls scripts/measure_*.praat | sed 's/.*measure_\(.*\)\.praat/\1/'); fi
for name in "$@"; do
  mkdir -p "expected/$name"
  program=$PRAAT
  if [ "$name" = pitch_edits ]; then
    program=${PRAAT_PITCH_EDITOR:?set PRAAT_PITCH_EDITOR to the program that praat/build.sh makes}
  fi
  timeout 900 "$program" --FULL-TRUST --no-pref-files --no-plugins --run "scripts/measure_$name.praat" "$PWD/audio" "$PWD/expected/$name"
  echo "$name: $(ls "expected/$name" | wc -l) files, $(du -sh "expected/$name" | cut -f1)"
done
