# What Praat can do and Parla cannot

Made on 27 December 2026 from every command that Praat 7.0.04 registers (about 3,100 for more than 280 kinds of objects or combinations, and those of
its editors, with statistics and everything else counted too), compared with what a person can reach in Parla. The first scope, in SPEC.md, was drawn up
from an idea of what is central, not from such a list. That is how vowels, and the alignment of words, came to be missing.

## A. Everyday work

Most of this was missing when the list was made and is there now: correcting pitch and pulses by hand, editing and filtering the sound, pauses, channels, tools for
labels and tiers, phonetic symbols ([HANDWORK.md](HANDWORK.md)). Still missing:

- Transcribing words in other languages than English, and telling speakers apart ([WORDS.md](WORDS.md))
- Long recordings (LongSound), of which only a part is read: here the whole recording is held in memory

## B. Measurements for speech research

MFCC, mel and bark spectrograms, the cochleagram, slope and tilt of spectra, energy of bands and GNE were missing and are there now. Still missing:

- Pitch by subharmonic summation (SHS) and SPINET
- The amplitude envelope and its modulation; level crossings; autocorrelation and cross-correlation of sounds; the time warp between two recordings
- Automatic pitch stylisation as numbers; the ceiling of each part of a recording (OptimalCeilingTier)
- Simple statistics and plots of the measured tables: box plots, t tests, analysis of variance

## C. Making and changing sound

- Change gender; hum and sine of a pitch contour; tones and formulas; noise vocoding by filtering in bands
- eSpeak speech synthesis for its own sake (comes with the aligner)
- The full Klatt synthesiser and the articulatory synthesiser

## D. Files

- Read: binary and chronological TextGrids, Praat's Formant, PitchTier and PointProcess files, NIST, NeXT/Sun, raw samples
- Write: those objects; AIFF, FLAC, 24- and 32-bit WAV; figures as PDF or SVG with axes as in Praat's picture window

## E. Not speech analysis, or a world of its own

Praat's scripting language and formulas; listening experiments; Optimality Theory; neural networks, hidden Markov models, discriminant and
principal component analysis, multidimensional scaling; EEG; photographs; the spelling checker.
