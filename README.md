# Parla

Measure, annotate and modify recorded speech, in the browser: **<https://joshuamandel.com/parla/>**

The start page has demos to try, a comparison with Praat in functions and speed, and how this was made. The app itself is at
<https://joshuamandel.com/parla/app.html>.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.webp">
  <img src="docs/screenshot-light.webp" alt="A sentence in the app: waveform, spectrogram with pitch and formants, words and phones, and measurements of a selected vowel">
</picture>

The analyses are those of [Praat](https://praat.org) by Paul Boersma and David Weenink, translated from its source code
(version 7.0.04) into Rust and compared with it. The interface is new. This project is not affiliated with Praat.

- Pitch, formants, intensity, harmonics-to-noise ratio, jitter, shimmer, CPPS, spectrum and spectral moments
- Interval and point tiers, read and written as TextGrid
- Changing pitch and duration
- Tables of many recordings, whole or by labelled intervals
- Recording from the microphone. Sound stays on the device; the site has no server and works offline after the first visit

Samples: [a sentence by a woman](https://joshuamandel.com/parla/app.html#sample=woman), [by a man](https://joshuamandel.com/parla/app.html#sample=man),
[a sustained vowel](https://joshuamandel.com/parla/app.html#sample=vowel), [a creaky voice](https://joshuamandel.com/parla/app.html#sample=creaky)
([sources and licences](web/samples/LICENSES.md)). Shortcuts, privacy and differences from Praat are on the
[About page](https://joshuamandel.com/parla/about.html).

[How Praat tracks formants](https://joshuamandel.com/parla/formant-tracking.html) explains with pictures how formants are found and
connected into lines.

**[Trials](https://joshuamandel.com/parla/trials.html)** is a second page for experiments with hundreds of short recordings, such as
altered-feedback sessions made with Audapter. It follows the procedure in the public manual of the Speech Motor Neuroscience Group at
UW–Madison ([guide](https://kb.wisc.edu/smng/89601)), and reads and writes the files of the group's tools. It is independent of the
group and not endorsed by it. Design: [docs/TRIALS.md](docs/TRIALS.md).

## Command line

    cargo install --git https://github.com/jmandel/parla parla-cli

`parla measure` prints one row for each file or labelled interval, with all measurements. Here the vowels of one of the samples, and
a few of the columns (vowels shorter than 0.1 s have no CPPS, which it says on standard error):

    $ parla measure --tier vowels web/samples/batch/clb_old.wav | cut -d, -f2-4,6,26,35
    label,from,to,pitch_median_hz,f1_median,f2_median
    aw,0.232,0.372,180.45904970729623,897.5014842211269,1392.215990225906
    ow,0.372,0.552,184.45892203682357,458.4901173775426,979.1383748404376
    aa,0.642,0.732,175.8349403698411,655.5166769544182,1380.07293076296
    uw,0.902,0.952,164.5527646198398,234.0947671740855,2392.142061635227
    ae,1.042,1.192,160.79576077502855,717.6869451219254,2043.821816257567
    iy,1.232,1.452,151.88311439597413,353.087025168213,2736.0110624932386

There are also `pitch`, `formants`, `intensity`, `harmonicity`, `voice`, `cpps`, `spectrum`, `ltas`, `pauses`, `speech`, `bark`,
`mel`, `cochleagram` and `mfcc`. `parla vowels --tier vowels
*.wav` prints one row for each vowel with F1 to F4, and with `--summary` means and ellipses; `ceiling` tells how well each formant
ceiling fits; `vowel` makes a vowel from F1 and F2, and
`filter` moves the formants of a recording, and `align` finds the words and phones of a text that you give it. `parla edit speech.wav "cut 1.2 1.5" "append more.wav" "scale-peak 0.99" -o new.wav` changes the
sound step by step, with its TextGrid if there is one, and `split` writes each labelled part as a file. `--channel 2` analyses one channel
instead of the mean of all. All settings are options (`parla pitch --help`),
and `--format json` gives JSON.

## Building

    cargo build --release                 # target/release/parla
    cargo test

This needs a C++ compiler too, for the synthesiser eSpeak NG that `parla align` uses ([third_party/espeak-ng](third_party/espeak-ng/README.md)).

The site needs the target `wasm32-unknown-unknown`, `wasm-bindgen` in the version that `crates/parla-wasm/Cargo.toml` names, and
[Bun](https://bun.sh):

    web/scripts/build-wasm.sh
    web/scripts/build-trials-wasm.sh
    web/scripts/get-wasi-sdk.sh ~/wasi-sdk && WASI_SDK=~/wasi-sdk web/scripts/build-align.sh    # aligning texts
    web/scripts/build-transcribe.sh    # finding words; fetches 35 MB once
    web/scripts/build-mfa.sh           # aligning English texts as MFA does; after build-align.sh; needs unzip; fetches 99 MB once
    cd web && bun install && bun run build    # static files in web/dist; `bun dev` while working on it

| Folder | |
|---|---|
| `crates/parla-core` | the analyses, as a library without input or output |
| `crates/parla-cli`, `crates/parla-wasm` | command line; bindings for the browser |
| `crates/parla-mfa` | aligning English texts by the method of the Montreal Forced Aligner |
| `web` | the site: React and TypeScript, which draw but do not analyse |
| `parity` | the comparison with Praat |

## Comparison with Praat

Scripts in [`parity`](parity/README.md) ran Praat 7.0.04 on eleven recordings with several settings each, and its answers are stored at full
precision. `cargo test` repeats every measurement and fails if one differs by more than the tolerance for its kind, for example one millionth
for a pitch or formant frequency, or if a single frame differs in being voiced. The same comparisons run in WebAssembly, as in the browser.
[docs/SPEC.md](docs/SPEC.md#agreement-with-praat) has the tolerances, and the [About page](https://joshuamandel.com/parla/about.html#praat) the
largest differences and what is different on purpose.

## Speed

How long the analyses take beside Praat's, and how to measure it: [parity/speed](parity/speed/README.md).

## Licence

GPL-3.0-or-later, as Praat, whose code this is derived from: copyright Paul Boersma, David Weenink and contributors. Each file names the files of
Praat it comes from. Notices of other software: [web/public/licences.txt](web/public/licences.txt). Sample recordings:
CMU ARCTIC and VocalSet, under their own free licences ([web/samples/LICENSES.md](web/samples/LICENSES.md)).
