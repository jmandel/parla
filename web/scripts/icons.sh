#!/usr/bin/env bash
# Makes the PNG icons from public/icon.svg. Needs rsvg-convert. Systems that cut icons to their own shape get a full square.
set -euo pipefail
cd "$(dirname "$0")/../public"
square() { sed "s/rx=\"3\" //; s/<g fill/<g transform=\"translate(8 8) scale($1) translate(-8 -8)\"><g fill/; s/<\/svg>/<\/g><\/svg>/" icon.svg; }
for size in 192 512; do rsvg-convert -w $size -h $size icon.svg -o icon-$size.png; done
square 0.85 | rsvg-convert -w 180 -h 180 -o icon-180.png
square 0.72 | rsvg-convert -w 512 -h 512 -o icon-maskable-512.png
