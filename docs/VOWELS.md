# Vowels and formants

Everything Praat 7.0.04 does with formants and vowels, apart from the full Klatt synthesiser, and where a person finds it here. The list was made
from Praat's menus (`fon`, `LPC`, `dwtools`), not from memory; a line is done when it is compared with Praat and can be reached.

## Finding formants: Analyze, Settings, Formants

| Praat | Here |
|---|---|
| To Formant (burg) | done |
| To Formant (keep all), (sl), (robust) | Settings, Formants, Method: Burg; Burg, keep all; split Levinson; robust |
| To FormantPath (burg, robust); Path finder; Set path; Set optimal path; Extract Formant | Ceiling: fixed, or automatic. With an automatic one, the panel shows the ceilings used in the selection, and the CSV file those of every frame; a person can choose another for a selection |
| Get optimal ceiling; To Formant (interval), (interval, constrained), (interval, constrained, robust); Get optimal formant ceiling | "Ceiling for this selection": the stress of each, the lowest marked. The lowest is not always right, so nothing is applied by itself |
| Track | done |
| FormantModeler: fit, stress, smoothness, model values, variance of parameters, outliers | used by the above; numbers on the command line |
| Get minimum, maximum, their times, quantile of bandwidth, number of formants, List formant slope | Formants, "More"; command line |
| Formula, Sort | not planned: for scripts |
| Speckle, Draw tracks, Scatter plot, Draw as grid | the app's own drawing |

## The spectrum behind them: Analyze, Spectrum

| Praat | Here |
|---|---|
| To LPC (autocorrelation, covariance, burg, marple, robust); To Formant; coefficients, gain | engine and command line (`parla lpc`) |
| LPC: To Spectrum (slice) | drawn over the spectrum of the selection, with the formants marked |
| LPC: To VocalTract (slice) | the vocal tract's area from glottis to lips, under the spectrum |
| Filter (inverse) | "Voice source": the sound without its formants, to hear and save |
| To FormantFilter; Formant & Spectrogram: To IntensityTier | engine and command line (`parla formant-filter`, `parla formants --levels`) |

## Methods and linear prediction, where Praat surprises

Coefficients, gains and formants of all methods are Praat's, natively to the last bit (`parity/scripts/measure_formant_methods.praat`,
`measure_lpc.praat`, `measure_lpc_filter.praat`, `measure_lpc_slice.praat`, `measure_formant_queries.praat`, `measure_formant_filter.praat`).

- Split Levinson finds zeroes only to within what makes its polynomial smaller than 1e-5, so the last digits of its frequencies are arbitrary, and all
  its bandwidths are 50 Hz. In some frames it gives up; the formants are then those of a lower order. With more than 6.5 formants Praat reads
  beyond a table; here that is refused.
- Marple's method multiplies where Marple's article adds (`d [k + 1] = d [k] * q3 * a [k]`). Here the same.
- Filter and Filter (inverse) change only the first channel. Here all channels.
- To VocalTract (slice) and Filter (inverse) with filter at time crash Praat where the recording is silent. Here the first gives an error, and
  the second changes nothing.
- With "Get minimum", the parabola between frames can go below 0 Hz; Praat then gives a time but no value. Here neither.
- List formant slope: an exponential can run away to 1e100 Hz before the end of the range. Praat gives the numbers; here it does not fit.
- Down to Table fails for most results of To Formant (keep all), because these can have more formants than Praat expects.

None of this uses random numbers.

## The automatic ceiling, where Praat surprises

The formants, stresses, costs and paths are equal to Praat's (`parity/scripts/measure_formant_path.praat`, `measure_formant_interval.praat`,
`measure_formant_modeler.praat`). These points of Praat 7.0.04 are worth knowing:

- The path finder ends at the dearest candidate instead of the cheapest, so the ceiling of the last few frames of a recording can be odd. Here
  the same, to be equal.
- In frames where no candidate has a formant, as in digital silence, the path finder stops with a fault. Here the path goes on.
- After Set path or Set optimal path, Extract Formant stops with a fault, because the path then holds the ceiling and not its number. Here a
  person's choice is kept beside the path, and wins.
- Get optimal formant ceiling, To Formant (interval), its two variants, and To OptimalCeilingTier stop with a fault. Here they work (without the
  tier); they are compared with the commands for the steps that they consist of. In Praat's form of the robust variant, the highest ceiling and the
  highest F2 are not used: the lowest take their place. Here they are used.
- Where the first candidate has no stress, Praat calls it the best. Here it is the one with the least known stress.
- The weights "Equal" in a FormantModeler are in fact those of "Q-factor". Here equal means equal, as in Praat's DataModeler.
- With the robust method, FormantPath raises the high frequencies twice before the second step. Here the same.

None of this uses random numbers.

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
| FormantGrid: points for frequency and bandwidth; To Formant; Filter, Filter (no scale); Create FormantGrid | Edit, Formants: move F1 to F5 of a recording, hear the result, and see what is measured in it (our own method, see below) |
| Filter (one formant), with one formant in place | engine and command line |
| PointProcess: To Sound (phonation), (pulse train), (hum) | the source for the above |
| Create KlattGrid from vowel | engine: the same vowel by Praat's Klatt synthesis |
| The rest of KlattGrid; articulatory synthesis | not planned |

## Changing the formants of a recording

`move_formants`, for the app and `parla filter`, is ours and not Praat's. The procedure in Praat's manual ("Source-filter synthesis 4":
resample, linear prediction, inverse filter, filter with the changed formants) does not keep the voice: run in Praat with unchanged formants,
it gives the recording back with a difference only 0.8 to 15 dB below it for eight of the ten recordings with sound, and above it for the other
two. So ours undoes the filter of the measured formants and applies that of the moved ones, to the recording itself. Unmoved parts stay the
same. If Praat made the sound with known formants, by its formant filter or its Klatt synthesis, the result has the samples that Praat makes
with the new ones; this is tested. Praat's procedure is there too, sample for sample: `parla filter --as-praat`.

In 54 vowels of natural speech, measured again after moving them (median, and nine out of ten): F1 by 100 Hz up or down, 27 and 73 Hz off its
target; F2 by 200 Hz, 35 and 142 Hz off; level 0.7 and 3.2 dB changed; jump at the edges 0.3 and 1.7 dB. Bandwidths below 50 Hz count as 50 Hz,
and a result more than ten times as loud, as when formants lie on top of each other, is refused.

Most of what F1 is off is the measurement. Linear prediction finds a formant some way towards the nearest harmonic of the voice, before and
after. 45 synthetic vowels with the same pitches and formants, whose true formants are known, gave: F1 moved by 100 Hz, measured 24 to 28 Hz
from the target, truly 10 to 15 Hz from it; F2 moved by 200 Hz, measured 11 to 14 Hz, truly 5 Hz. We tried to correct the grid until the
measurement agreed (up to three rounds). The measured error fell to 1 to 3 Hz, but the true F1 came no nearer and the true F2 went to 15 to
20 Hz, so this is left out. `moved_formants` tells what was asked for and what is measured, and `parla filter` prints it. The errors of 100 Hz
and more in F2 are in vowels where F2 itself is hard to measure, above all /uw/, and when F1 is moved below the pitch no measurement can find it.

Two cases do worse. Where F1 is measured wider than 200 Hz, a move by a third ends 38 Hz from its target in the median vowel and 92 Hz in one of
ten, and part of that is a real shortfall: the filter that is undone is then only roughly that of the voice. And a stretch should be a vowel. In
a voiceless consonant F1 is often not found, the first formant is then what was F2, and that is what gets moved. In `sentence_male` between 1
and 1.2 s, half consonant and half a vowel with a wide F1, F1 times 1.33 was asked as 744 Hz and measured as 640.

## Rules

Those of [SPEC.md](SPEC.md): compared with Praat on all recordings with standard and other settings, native and in WebAssembly, tolerance for frequencies 1e-6 and
for bandwidths 1e-5 relative, for sound samples 1e-6 of full scale; no exceptions. Settings and defaults are defined in the
engine. Each method says when Praat uses random numbers.

Nothing above uses random numbers, except in name: Praat adds noise of zero amplitude to a KlattGrid made from a vowel. The vowel editor
cannot be scripted. Its sound is compared with the same steps taken by commands: FormantGrid, PitchTier, "To Sound (pulse train)",
"Filter (no scale)", "Scale peak", and formulas for its fades.
