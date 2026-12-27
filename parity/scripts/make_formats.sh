#!/usr/bin/env bash
# Creates the small files in parity/formats: the same signals in every encoding that praatrs reads.
# Needs python3, ffmpeg and lame. The results are committed; run it only to add a format.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$PWD/formats
mkdir -p "$out"
ff() { ffmpeg -v error -y -bitexact "$@"; }

# Lossless: 200 stereo samples that use the full range, and the same with values that
# lie halfway between two 16-bit numbers or beyond full scale.
python3 - "$out" <<'PY'
import math, random, struct, sys
random.seed(20261226)
def write(name, frames, rate=16000):
    data = b"".join(struct.pack("<dd", *f) for f in frames)
    head = struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + len(data), b"WAVE", b"fmt ", 16,
                       3, 2, rate, rate * 16, 16, 64, b"data", len(data))
    open(f"{sys.argv[1]}/{name}.wav", "wb").write(head + data)
tone = [math.sin(2 * math.pi * 700 * i / 16000) for i in range(200)]
write("f64", [(-1.0 if i == 7 else 0.99999 * t, random.uniform(-1, 0.99999)) for i, t in enumerate(tone)])
write("clipping", [(1.2 * t, (random.randrange(-32769, 32769) + 0.5) / 32768) for t in tone])
PY
src=$out/f64.wav
for f in u8 s16le s24le s32le f32le mulaw alaw; do ff -i "$src" -c:a "pcm_$f" "$out/$f.wav"; done
ff -i "$src" -af "pan=3.0|c0=c0|c1=c1|c2=c0" -c:a pcm_s24le "$out/extensible.wav"
for f in s8 s16be s24be s32be; do ff -i "$src" -c:a "pcm_$f" "$out/$f.aiff"; done
ff -i "$src" -c:a pcm_s16le -f aiff "$out/sowt.aifc"
ff -i "$src" -c:a pcm_f32be -f aiff "$out/fl32.aifc"
ff -i "$src" -c:a flac -sample_fmt s16 "$out/s16.flac"
ff -i "$src" -c:a flac -sample_fmt s32 "$out/s24.flac"
# Cut off in the middle of a sample; the header still claims all of them.
head -c 501 "$out/s16le.wav" > "$out/truncated.wav"

# Lossy, from half a second of speech.
speech=$out/speech.wav
ff -i audio/sentence_female.wav -t 0.5 -c:a pcm_s16le "$speech"
lame --quiet -b 48 "$speech" "$out/speech.mp3"
lame --quiet -t -b 48 "$speech" "$out/speech_no_info.mp3"
{ cat "$out/speech.mp3"; printf 'TAG%0125d' 0; } > "$out/speech_id3v1.mp3"
ffmpeg -v error -y -i audio/stereo_offset.wav -t 0.3 -ar 44100 -c:a libmp3lame -b:a 64k -metadata title=x "$out/stereo_id3v2.mp3"
ff -i "$speech" -c:a libvorbis -q:a 4 "$out/speech.ogg"
ff -i "$speech" -c:a aac -b:a 48k "$out/speech.m4a"

# Lossy with the original beside it, to check length and delay at several sample rates; an odd number of samples.
# Speech that never repeats, with another part of the sentence in the second channel.
for spec in 8000:1 16000:1 22050:2 44100:1 48000:2; do
  rate=${spec%:*} channels=${spec#*:}
  name=$out/lossy_${rate}_$channels
  pan="pan=mono|c0=c0"
  [ "$channels" = 2 ] && pan="asplit[a][b];[b]atrim=start=1.1,asetpts=PTS-STARTPTS[c];[a][c]amerge"
  ff -i audio/sentence_female.wav -filter_complex \
    "$pan,atrim=start=0.3,asetpts=PTS-STARTPTS,aresample=$rate,atrim=end_sample=$((rate / 4 + 137))" "$name.flac"
  ff -i "$name.flac" -c:a libvorbis -q:a 5 "$name.ogg"
  # The movie's unit of time: that of the audio, or as in most files a millisecond, which cannot give the exact length.
  ff -i "$name.flac" -c:a aac -b:a 192k -movie_timescale "$rate" "$name.m4a"
  ff -i "$name.flac" -c:a aac -b:a 192k -movie_timescale 1000 "${name}_ms.m4a"
done
ff -i "$out/lossy_16000_1.flac" -c:a aac -b:a 192k "$out/lossy_16000_1.aac"
ls -l "$out"
