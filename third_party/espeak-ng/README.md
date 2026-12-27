# eSpeak NG, as in Praat 7.0.04

A speech synthesiser by Jonathan Duddington, Reece H. Dunn and others, GPL-3.0-or-later (`ucd.h`, `case.cpp`, `categories.cpp`,
`proplist.cpp`: also Reece H. Dunn). This is the copy in Praat's source code, `external/espeak` at the tag `v7.0.04`, where Paul Boersma and David
Weenink turned it into C++ that reads its data from memory (eSpeak NG "1.52-dev"). Parla uses it to align a text with a recording:
the result is that of Praat only if the synthetic voice is, to the last sample. So it is not the current eSpeak NG.

| Folder | |
|---|---|
| `src` | Praat's files, 1.4 MB. Six are changed: `wavegen`, `synthesize`, `klatt`, `.cpp` and `.h`. Six variables that keep their value from one text to the next can be set back to what they are when a program starts. Every change has a comment "parla" |
| `glue` | Ours: what these files need of Praat's own library, and the functions that Parla calls |
| `data` | 0.94 MB: all languages' and voices' definitions, and the dictionaries of English and Spanish |

Left out of `src`: the data as source code (54 MB), and what Praat does not compile either.

Two things are compiled from it: `crates/parla-espeak` with the C++ compiler of the system, for the command line, and
`web/scripts/build-align.sh` with [wasi-sdk](https://github.com/WebAssembly/wasi-sdk) to WebAssembly, for the browser. The module
imports nothing: it can reach neither files nor the network nor a clock.

**Another language** needs only its dictionary in `data`:

    python3 third_party/espeak-ng/extract.py <praat>/external/espeak <folder>    # all 117 dictionaries
    cp <folder>/nl_dict third_party/espeak-ng/data/

All 117 together are 22 MB; Dutch, German and French have 65 KB each, Russian 8.5 MB. Languages that write foreign words in the Latin
alphabet need English too. `PARLA_ESPEAK_DATA=<folder>` builds the command line with all of them.

**Checked** (`crates/parla-espeak/tests/praat.rs`, `web/src/engine/align/align.test.ts`): samples and events are Praat's in all 137 languages and 96
of the 104 voices, natively and in WebAssembly. The other eight have a breathy noise, for which Praat takes the time in seconds as the seed: with the same
seed they are equal as well. Praat's aligner does not use them.
