# Vowels and formants

Everything Praat 7.0.04 does with formants and vowels, apart from the full Klatt synthesiser, and where a person finds it here. The list was made
from Praat's menus (`fon`, `LPC`, `dwtools`), not from memory; a line is done when it is compared with Praat and can be reached.

## Finding formants: Analyze, Settings, Formants

| Praat | Here |
|---|---|
| To Formant (burg) | done |
| To Formant (keep all), (sl), (robust) | Method: Burg, Burg without the 50 Hz margin, split Levinson, robust |
| To FormantPath (burg, robust); Path finder; Set path; Set optimal path; Extract Formant | Ceiling: fixed, or automatic. Automatic draws the chosen ceiling along the recording and lets a person choose another for a selection |
| Get optimal ceiling; To Formant (interval), (interval, constrained), (interval, constrained, robust); Get optimal formant ceiling | "Best ceiling for this selection", with its stress beside those of the other ceilings |
| Track | done |
| FormantModeler: fit, stress, smoothness, model values, variance of parameters, outliers | used by the above; numbers on the command line |
| Get minimum, maximum, their times, quantile of bandwidth, number of formants, List formant slope | Formants, "More"; command line |
| Formula, Sort | not planned: for scripts |
| Speckle, Draw tracks, Scatter plot, Draw as grid | the app's own drawing |

## The spectrum behind them: Analyze, Spectrum

| Praat | Here |
|---|---|
| To LPC (autocorrelation, covariance, burg, marple, robust); To Formant; coefficients, gain | engine and command line |
| LPC: To Spectrum (slice) | drawn over the spectrum of the selection, with the formants marked |
| LPC: To VocalTract (slice) | the vocal tract's area from glottis to lips, under the spectrum |
| Filter (inverse) | "Voice source": the sound without its formants, to hear and save |
| To FormantFilter; Formant & Spectrogram: To IntensityTier | engine and command line |

## Seeing vowels: a new mode, Vowels

The plane of F1 and F2 as phoneticians draw it, F1 downwards and F2 to the left.

- One mark for each labelled interval of a tier, from this recording or from all files in Batch, written as its label. Click one to hear it; double-click
  opens it in Analyze. Medians over the middle half, or the value at the middle.
- Means and ellipses for each vowel (Table: scatter plot with ellipses), in hertz, bark, mel, ERB or logarithmic.
- Published vowels behind them: Peterson and Barney 1952, Pols and Van Nierop 1973, Weenink 1985, Hillenbrand and others 1995, as in Praat, by
  group of speakers, with their sources.
- The table, and CSV.

## Making vowels: Vowels, and Edit

| Praat | Here |
|---|---|
| VowelEditor: click or draw in the plane and hear it; trajectory: extend, shift, reverse, duration; F3 and F4 rules; pitch and its change; vowel marks; Extract FormantGrid, Extract Trajectory as Table, Publish Sound | Vowels: press in the plane to hear that vowel, draw to hear it glide |
| FormantGrid: points for frequency and bandwidth; To Formant; Filter, Filter (no scale); Create FormantGrid | Edit, Formants: move F1 to F5 of a recording and hear the result |
| Filter (one formant), with one formant in place | engine and command line |
| PointProcess: To Sound (phonation), (pulse train), (hum) | the source for the above |
| Create KlattGrid from vowel | engine: the same vowel by Praat's Klatt synthesis |
| The rest of KlattGrid; articulatory synthesis | not planned |

## Rules

Those of [SPEC.md](SPEC.md): compared with Praat on all recordings with standard and other settings, native and in WebAssembly, tolerance for frequencies 1e-6 and
for bandwidths 1e-5 relative, for sound samples 1e-6 of full scale; no exceptions but those that Praat's own answers show. Settings and defaults are defined in the
engine. Each method says when Praat uses random numbers.
