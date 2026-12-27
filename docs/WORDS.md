# Words: finding and aligning them

Aim: a person opens or records speech and gets words and phones labelled without typing or adjusting anything, and can correct every step. Two
parts, usable apart: **align** given words with the sound, and **transcribe** to get the words.

Praat 7.0.04 has both: Align interval speaks the text with eSpeak NG and warps that onto the recording (`dwtools/SpeechSynthesizer_and_TextGrid.cpp`,
`fon/TextGrid_Sound.cpp`), and Transcribe interval runs Whisper models, which the user has to download and install (`fon/SpeechRecognizer.cpp`).

## What a person sees

- One command, **Label words**, for the selection or the whole recording. Without text, it transcribes first; with text, typed or in an interval
  of a tier, it only aligns. The result is a tier of words and one of phones, ordinary tiers that can be edited, undone and exported.
- The words that were heard appear in a line that can be corrected; Enter aligns again.
- Where the recogniser was unsure, the other readings are offered at that word, the best fitting first. Nothing is hidden: labels that a machine
  made are marked as such until someone edits or confirms them.
- What needs a download says its size before it starts, once; after that it works offline. Sound never leaves the device.
- Batch: label all files. Trials: say which trials seem to hold another word than the expected one, for a person to check. Never exclude one by itself.

## Parts

1. **Praat's aligner.** The same boundaries as Praat, compared like everything else: silences trimmed, MFCC, dynamic time warping, words and
   phones. eSpeak NG (GPL, as Parla) is compiled from Praat's copy to a WebAssembly module of its own, loaded only when needed, English first;
   other languages are loaded one at a time. The rest is Rust in `parla-core`.
2. **A recogniser.** Small, for the browser, with a licence that allows distribution with GPL software. Chosen by measurement: word errors on
   recordings that were not in its training as far as that can be known, download, time and memory in one thread without cross-origin isolation (GitHub Pages
   cannot set its headers).
3. **Several readings.** The recogniser's best few, each aligned and scored against the sound.
4. **A better aligner than Praat's**, only if measured to be better against boundaries placed by people. Praat's method stays available and
   comparable. Candidates: a small network with phone probabilities; a better voice than eSpeak's as reference.

## Rules

Those of [SPEC.md](SPEC.md). Praat's method is compared with Praat, natively and in WebAssembly, without exceptions. Learned models cannot be
compared with Praat: their quality is measured against people's labels, and the pages say how good they are and on what. Models are fetched by checksum at
build time, not kept in git. The app opens as fast as before: none of this is loaded until it is used.
