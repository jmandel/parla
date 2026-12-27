#!/usr/bin/env bash
# Analyses a whole session with praatrs at varied settings, has the lab's tools do the same from the settings alone, and compares
# every number. Usage: whole_session.sh SESSION WORKDIR   (after regenerate.sh with the same WORKDIR; about 2 s per trial)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
session=$(cd "$1" && pwd)
cd "$2"
rm -rf whole own
(cd "$here/../.." && cargo build --release -p praatrs-trials --example lab_files)
tool="$here/../../target/release/examples/lab_files"
"$tool" write "$session" own
cp -r own whole
rm whole/dataVals.mat
cp "$session/expt.mat" "$session/data.mat" whole/
docker run --rm --network none --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD:/work" -v "$here:/parity:ro" \
  -v /usr/lib:/host:ro -v "$PRAAT:/praat:ro" -e PATH="/work/bin:/usr/bin:/bin" praatrs-octave \
  octave-cli --quiet --no-init-file /parity/octave/run_session.m > octave.log
"$tool" compare own whole
rm -rf whole own
