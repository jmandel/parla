# Status

## Done
- All analyses in [docs/SPEC.md](docs/SPEC.md), compared with Praat 7.0.04, native and in WebAssembly
- Reading WAV, AIFF, FLAC, MP3, OGG and M4A; TextGrid in both directions; command line
- The app: Analyze, Edit pitch & duration, Batch, recording, samples, offline use
- [Vowels and formants](docs/VOWELS.md): vowel charts, changing the formants of a recording, automatic ceiling, all of Praat's formant methods
- [Working by hand](docs/HANDWORK.md): correcting pitch and pulses, pauses and label tools, editing and filtering sound, more measurements
- [Words](docs/WORDS.md): speech-to-text for English, words and phones aligned as Praat does, corrected in one line of text
- [Trials](docs/TRIALS.md): formants of whole experimental sessions, with a simulated participant as example

## Under way
- [Say that again?](docs/AGAIN.md): an experiment that is recorded and analysed on one device, with an app made for it

## Not tried yet
- Listening with human ears to moved formants, edited sounds and the voice source; so far they are only measured
- Real microphones other than the browser's test device; Safari; screen readers
- Trials with a complete word session of a real participant that analysts have processed. Public recordings of held vowels and public files with
  analysts' values have been tried: see `crates/parla-trials/fit/README.md`
- The folder picker of Chrome, except by hand

## Known differences and limits
- What Praat can do and Parla cannot: [docs/GAPS.md](docs/GAPS.md)
- "Differences on purpose" on the About page, and "Agreement with Praat" in docs/SPEC.md
- CPPS with the fit "Robust slow" is compared with single frames of Praat, for the reason given in `parity/scripts/cepstrum_settings.praat`
- Trials: with a strong hum in the recording, formants can sit on the hum. Such trials are listed for checking, but the recommended LPC order
  does not take the hum into account

## Ideas
- Vowel charts normalized for the speaker (Lobanov, Nearey); a live vowel chart while recording
- Use from JavaScript and Python
