# Status

## Done
- All analyses in [docs/SPEC.md](docs/SPEC.md), compared with Praat 7.0.04, native and in WebAssembly
- Reading WAV, AIFF, FLAC, MP3, OGG and M4A; TextGrid in both directions; command line
- The app: Analyze, Edit pitch & duration, Batch, recording, samples, offline use
- [Trials](docs/TRIALS.md): formants of whole experimental sessions, with a simulated participant as example

## Not tried yet
- Real microphones other than the browser's test device; Safari; screen readers
- Trials with recordings of a real participant; the folder picker of Chrome, except by hand

## Known differences and limits
- "Differences on purpose" on the About page, and "Agreement with Praat" in docs/SPEC.md
- CPPS with the fit "Robust slow" is compared with single frames of Praat, for the reason given in `parity/scripts/measure_cepstrum.praat`

## Ideas
- Automatic choice of the formant ceiling (Praat's formant path)
- Use from JavaScript and Python
- Forced alignment of words and phones
