#!/usr/bin/env bash
# Usage: regenerate.sh WORKDIR   (needs docker, git, and $PRAAT, a Praat binary that runs without a display)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$1
mkdir -p "$work"
cd "$work"
clone() { [ -d "$2" ] || { git clone -q "https://github.com/carrien/$1" "$2"; git -C "$2" checkout -q "$3"; }; }
clone free-speech free-speech 3235b91
clone wave_viewer wave_viewer 83e751f
docker build -q -t praatrs-octave - < "$here/Dockerfile" > /dev/null
# The rules of check_dataVals are inside a function that opens a window: take out the one that decides.
mkdir -p rules bin
awk '/^function errors = get_dataVals_errors/ {on=1} on {print} on && /^end/ {exit}' free-speech/speech/check_dataVals.m > rules/get_dataVals_errors.m
# The tools call Praat by its Windows path, which the shell looks up as a name. It uses this computer's libraries.
cat > 'bin/C:\Users\Public\Desktop\Praat.exe' <<'SH'
#!/bin/sh
# Recent versions of Praat ask before a script may write a file. These two write their results, inside a container without network.
exec /host/ld-linux-x86-64.so.2 --library-path /host /praat --FULL-TRUST "$@"
SH
chmod +x bin/*
rm -rf session
docker run --rm --network none --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD:/work" -v "$here:/parity:ro" -v "$here/../audio:/audio:ro" \
  -v /usr/lib:/host:ro -v "$PRAAT:/praat:ro" -e PATH="/work/bin:/usr/bin:/bin" praatrs-octave \
  octave-cli --quiet --no-init-file /parity/octave/make_session.m
rm -rf "$here/session"
cp -r session "$here/session"
