# Agreement with Praat

- `audio/`: recordings. `praat_test.wav` and `praat_example.wav` come from Praat's source code (`test/fon/test.wav` and
  `test/fon/examples/example.wav`; GPL-3.0-or-later). The others are synthetic, made by `scripts/make_audio.praat`: the two
  sentences are spoken by eSpeak NG, which is part of Praat, and the rest comes from formulas and Praat's phonation synthesis.
- `formats/`: small audio files in every encoding, made by `scripts/make_formats.sh`.
- `textgrids/`: annotations written by Praat (`scripts/make_textgrids.praat`), the damaged files of Praat's own
  tests (`texio/`), and files written by Parla for Praat to read (`from_parla/`).
- `scripts/`: Praat scripts that measure them.
  `measure_align.praat` starts Praat anew for every case in `align_cases.tsv`, since a synthesis depends on those before it.
- `expected/`: what Praat 7.0.04 printed. Written only by `regenerate.sh`, never by hand.
- `crates/parla-core/tests/`, `crates/parla-espeak/tests/`: the comparisons, with the tolerances in `docs/SPEC.md`.

Rounding differs with the processor's instructions, and browsers have no AVX. So run the comparisons both ways;
the second uses the plain Fourier transform that browsers run:

    cargo test -p parla-core
    cargo test -p parla-core --no-default-features --features compressed

The same tests also run compiled to WebAssembly as in the web app, with Node 20 or later. A failing test stops the
others in its file.

    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/parity/wasm-test.mjs" \
      cargo test -p parla-core --target wasm32-unknown-unknown --no-fail-fast

Both compare everything, with the same tolerances (docs/SPEC.md, "Agreement with Praat"). For that, sin, cos and exp in
WebAssembly are those of the C library that Praat used here (`crates/parla-core/src/elementary.rs`).

To regenerate, build Praat 7.0.04 without a GUI and run it:

    git clone --depth 1 --branch v7.0.04 https://github.com/praat/praat.git && cd praat
    make PRAAT_GRAPHICS=barren PRAAT_AUDIO=none -j8
    PRAAT=$PWD/praat_barren /path/to/parla/parity/regenerate.sh

Praat's PitchEditor has commands that only a person with a window can give. `praat/pitch_editor.cpp` is the same Praat with these as commands for
scripts: it calls Praat's own functions, except for "Unvoice" and a click on a candidate, whose few lines stand in the window's code and are
copied. The script `measure_pitch_edits.praat` needs it:

    PRAAT_SRC=$PWD /path/to/parla/parity/praat/build.sh /some/folder/praat_pitch_editor
    PRAAT_PITCH_EDITOR=/some/folder/praat_pitch_editor PRAAT=$PWD/praat_barren /path/to/parla/parity/regenerate.sh pitch_edits

## The Montreal Forced Aligner

`mfa/` compares `crates/parla-mfa` with the real program and both with people. `mfa/expected/mfa.txt` has what MFA 3.4.5 gives for the sample recordings in `web/samples`,
written by `mfa/expected.py` from what `mfa/dump_reference.py` dumps. `mfa/expected/packed.txt` has what Parla's packed model gives for `mfa/cases.tsv`; the web app must give the same bits. The tests need the model, which is not in git:

    PARLA_MFA_MODEL=/folder/with/the/files cargo test --release -p parla-mfa      # PARLA_WRITE=1 writes packed.txt
    cd web && bun test src/engine/mfa

The folder has `final.alimdl`, `tree`, `lda.mat` and `phones.txt` from `english_us_arpa.zip`, and `english_us_arpa.dict`; `web/scripts/build-mfa.sh` fetches both.
