# Agreement with Praat

- `audio/`: recordings. `praat_test.wav` and `praat_example.wav` come from Praat's source code (`test/fon/test.wav` and
  `test/fon/examples/example.wav`; GPL-3.0-or-later). The others are synthetic, made by `scripts/make_audio.praat`: the two
  sentences are spoken by eSpeak NG, which is part of Praat, and the rest comes from formulas and Praat's phonation synthesis.
- `formats/`: small audio files in every encoding, made by `scripts/make_formats.sh`.
- `textgrids/`: annotations written by Praat (`scripts/make_textgrids.praat`), the damaged files of Praat's own
  tests (`texio/`), and files written by praatrs for Praat to read (`from_praatrs/`).
- `scripts/`: Praat scripts that measure them.
- `expected/`: what Praat 7.0.04 printed. Written only by `regenerate.sh`, never by hand.
- `crates/praatrs-core/tests/`: the comparisons, with the tolerances in `docs/SPEC.md`.

Rounding differs with the processor's instructions, and browsers have no AVX. So run the comparisons both ways;
the second uses the plain Fourier transform that browsers run:

    cargo test -p praatrs-core
    cargo test -p praatrs-core --no-default-features --features compressed

The same tests also run compiled to WebAssembly as in the web app, with Node 20 or later. A failing test stops the
others in its file.

    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/parity/wasm-test.mjs" \
      cargo test -p praatrs-core --target wasm32-unknown-unknown --no-fail-fast

WebAssembly brings its own sin, cos and exp, which differ from those of the C library that Praat used here in the last
digit of 3 to 10% of the values. In a few frames next to digital silence that decides the formants or the pitch. Praat
contradicts itself there too, and `expected/arbitrary_*` lists those frames from Praat's output alone
(`scripts/arbitrary_frames.praat`). Only the comparisons in WebAssembly read the lists; they print how many frames they
leave out.

To regenerate, build Praat 7.0.04 without a GUI and run it:

    git clone --depth 1 --branch v7.0.04 https://github.com/praat/praat.git && cd praat
    make PRAAT_GRAPHICS=barren PRAAT_AUDIO=none -j8
    PRAAT=$PWD/praat_barren /path/to/praatrs/parity/regenerate.sh
