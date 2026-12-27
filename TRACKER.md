# Status

## Done
- All analyses in [docs/SPEC.md](docs/SPEC.md), compared with Praat 7.0.04, native and in WebAssembly
- Reading WAV, AIFF, FLAC, MP3, OGG and M4A; TextGrid in both directions; command line
- The app: Analyze, Edit pitch & duration, Batch, recording, samples, offline use
- [Trials](docs/TRIALS.md): formants of whole experimental sessions, with a simulated participant as example

## Under way
- Vowels and formants: everything in [docs/VOWELS.md](docs/VOWELS.md)
- Interface: changes after a review as four kinds of user

## Not tried yet
- Real microphones other than the browser's test device; Safari; screen readers
- Trials with a complete word session of a real participant that analysts have processed. Public recordings of held vowels and public files with
  analysts' values have been tried: see `crates/parla-trials/fit/README.md`
- The folder picker of Chrome, except by hand

## Known differences and limits
- "Differences on purpose" on the About page, and "Agreement with Praat" in docs/SPEC.md
- CPPS with the fit "Robust slow" is compared with single frames of Praat, for the reason given in `parity/scripts/cepstrum_settings.praat`
- Trials: with a strong hum in the recording, formants can sit on the hum. Such trials are listed for checking, but the recommended LPC order
  does not take the hum into account

## Ideas
- Automatic choice of the formant ceiling (Praat's formant path)
- Use from JavaScript and Python
- Forced alignment of words and phones
