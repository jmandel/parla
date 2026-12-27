# What Praat can do and Parla cannot

Made on 27 December 2026 from every command that Praat 7.0.04 registers (about 3,100 for more than 280 kinds of objects or combinations, and those of
its editors, with statistics and everything else counted too), compared with what a person can reach in Parla. The first scope, in SPEC.md, was drawn up
from an idea of what is central, not from such a list. That is how vowels, and the alignment of words, came to be missing.

## A. Everyday work that is missing

| In Praat | Here now |
|---|---|
| **Correct the pitch by hand**: choose another candidate, octave up or down, unvoice (PitchEditor); path finder | only settings for the whole recording. The engine computes the candidates |
| Pitch: mean absolute slope, slope without octave jumps; smooth, interpolate, kill octave jumps | statistics in hertz, semitones, mel and ERB, without these |
| **Edit the sound**: cut, copy, paste, silence or reverse a part, fade, scale the level, join recordings, lengthen | none. Parts can be exported as WAV |
| Filter: pass or stop a band, pre- and de-emphasis, resample, reduce noise | none in the app; resampling inside the engine |
| **Find pauses and speech** (To TextGrid (silences), (speech activity)) | none |
| Align and transcribe words | under way: WORDS.md |
| Channels: listen to one, analyse one, extract, combine to stereo | drawn apart; analysed together |
| Tiers: duplicate, merge, find and replace in labels, count or list labels, move a boundary to a zero crossing, extract the labelled parts as files | add, rename, move, remove; edit labels |
| Phonetic symbols: a chart to choose from | typing only |
| Correct pulses by hand | none |
| Long recordings (LongSound), of which only a part is read | the whole recording is held in memory |

## B. Measurements for speech research that are missing

- MFCC, mel and bark spectrograms, cochleagram, loudness (the aligner brings MFCC)
- Slope, tilt and trend line of the long-term average spectrum; energy in a band and between two bands; pitch-corrected LTAS
- Glottal-to-noise excitation (GNE); a cepstrum of one moment with its peak
- Pitch by subharmonic summation (SHS) and SPINET
- The amplitude envelope and its modulation; level crossings; autocorrelation and cross-correlation of sounds; the time warp between two recordings
- Automatic pitch stylisation as numbers; the ceiling of each part of a recording (OptimalCeilingTier)
- Simple statistics and plots of the measured tables: box plots, t tests, analysis of variance

## C. Making and changing sound

- Change gender; hum and sine of a pitch contour; tones and formulas; noise vocoding by filtering in bands
- eSpeak speech synthesis for its own sake (comes with the aligner)
- The full Klatt synthesiser and the articulatory synthesiser

## D. Files

- Read: binary and chronological TextGrids, Praat's Pitch, Formant, PitchTier and PointProcess files, NIST, NeXT/Sun, raw samples
- Write: those objects; AIFF, FLAC, 24- and 32-bit WAV; figures as PDF or SVG with axes as in Praat's picture window

## E. Not speech analysis, or a world of its own

Praat's scripting language and formulas; listening experiments; Optimality Theory; neural networks, hidden Markov models, discriminant and
principal component analysis, multidimensional scaling; EEG; photographs; the spelling checker.
