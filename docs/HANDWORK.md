# Working on a recording by hand

The parts of [GAPS.md](GAPS.md) that belong in the first release. For all of them: the rules of [SPEC.md](SPEC.md); every result compared with Praat, natively and
in WebAssembly, with nothing left out; every change can be undone; nothing changes a value without showing it. A function counts as done when a person can
reach it in the app, not when the engine has it.

## 1. Correcting pitch and pulses (`pitch`)

In Analyze, **Correct pitch** shows Praat's candidates for every frame as faint dots around the contour, as its PitchEditor does.

- Click a candidate to choose it. For a selection: Octave up, Octave down, Fifth up, Fifth down, Unvoice, Voice (the best voiced candidate). Path finder with its costs is in Settings already.
- The same results as Praat's commands on the same candidates, also where no candidate is near the octave.
- A correction belongs to the document: kept with it, undone with it, drawn so that corrected frames can be told from measured ones, counted
  ("12 frames corrected", with "Undo all"), and marked in a column of the CSV. Pitch statistics, Edit and Batch's current file use the corrected contour.
- Changing a pitch setting that gives other candidates would lose corrections. The app says so and offers undo.
- Voice quality has its own pitch analysis (SPEC.md), so its **pulses** are corrected separately: add at the cursor, remove those in the selection. Jitter, shimmer and
  the rest follow. The panel says that they were corrected.
- The exported Praat script cannot repeat clicks. It says so, and works on a Pitch file exported beside it, if that is simple.
- Also: mean absolute slope, slope without octave jumps, Smooth, Interpolate, Kill octave jumps.

How the engine does it: `web/src/engine/types.ts`, "Corrections by hand"; on the command line `parla pitch` and `parla measure` with `--smooth`, `--interpolate`
and `--kill-octave-jumps`, and `parla pitch --format praat` for a Pitch file, which it also reads. Praat's results, except for these, which Praat does not have:
Voice, taking corrections back, and corrections that follow another analysis. Two things in Praat 7.0.04 may surprise: Interpolate draws its line from one frame before
the voiceless stretch's left neighbour to one after its right one, so that it does not quite meet them (here the same), and the voice report counts one pulse where
there are none (here 0).

## 2. Pauses and labels (`voice` for the engine, `web` for the rest)

- **Find pauses**: Praat's To TextGrid (silences), as a new tier with the labels that the person chooses. Threshold, shortest pause and shortest sounding part can be changed
  while the result is seen. Also To TextGrid (speech activity) by LTSF, for recordings with noise.
- Tiers: duplicate, merge, remove all text; a tier from the pauses.
- Labels: find, find and replace (plain text, whole label, or regular expression) in one tier or all; count of each label.
- Boundaries: move to the nearest zero crossing; the same for the selection.
- Extract the labelled parts of a tier as WAV files with their TextGrids, in one ZIP, by label if wanted.
- Phonetic symbols: a chart of the IPA beside the label being edited; a click inserts. Praat's backslash codes (`\sh`) are understood when typed or read, and can be written.

## 3. The sound (`io`)

Edit, **Sound**: a third choice beside Pitch and duration, and Formants.

- On the selection: cut, copy, paste at the cursor or over it, silence, reverse, fade in and out, change the level by dB, delete everything else.
  Cuts can be moved to zero crossings (on at first).
- On the selection or everything: pass or stop a band (Hann), filter with one formant, pre-emphasis, de-emphasis, reduce noise.
- On everything: scale the peak or the intensity, subtract the mean, resample, lengthen, insert or append another file, with overlap if wanted.
- Channels: choose what is analysed (the mean of all, as in Praat, or one) and what is heard; extract one; to mono; two files to stereo.
- Annotation follows: a cut removes its time from every tier and a paste makes room. Pitch and pulse corrections outside the changed part survive. Labels are never
  silently lost: what a cut would delete is named in the notice, with Undo.
- The opened file is never changed. The document holds the steps, the result is made from them, and undo goes back through them. Memory is limited: a step stores what it
  removed, not another copy of the recording.

### What the engine does with a step (`crates/parla-core/src/edit`)

The commands of Praat's Sound editor do not run without a window, so the comparison (`parity/scripts/measure_edit_sound.praat`) makes cut and paste from the
samples that its source chooses, and everything else with its commands.

- **Which samples.** A stretch has the samples whose centres are in it, both ends included, as Praat's Cut, Set part to zero and Extract part. A paste goes after the last
  sample whose centre is not later than the place. After a cut or a paste, time starts at 0 and the first sample is at half a sampling period.
- **Filters** work on whole sounds in Praat. On a selection the result is that of *Extract part* (rectangular), the filter, and the samples put back in their place. So
  the filter starts from silence at the left edge and stops at the right one: what rings on after the selection is cut off. A band filter, whose ringing goes both ways, takes the
  part and the zeros after it, up to a power of two, as a circle, so a little of the start can come out at the end and the other way around. Nothing is faded, so there can be a small step at an edge; that is why cuts and
  selections go to zero crossings at first. The peak becomes 0.99 after *one formant* and the emphases, as in Praat, unless the step says "as loud as before" or "as it comes".
- **Reduce noise** is the exception: the whole recording is processed and the selection taken from the result, so that the noise can be found anywhere and nothing happens at the edges.
  Praat refuses more than one channel here; each channel is done as if it were alone. Its "Remove noise" (hidden in 7.0.04) subtracts nothing, because 0 dB is a factor of 1;
  only its band filter works. In digital silence that makes undefined samples in Praat, and zeros here.
- **Lengthen** is for one channel, as in Praat, and at most three times.
- **Overlap** when a file is appended can be as long as the shorter of the two sounds.
- **Annotation.** *Extract part* and *Concatenate*, with one difference: an interval that a cut or an insertion went through stays one, where Praat gives both halves the label.
  If the pasted part has labels of its own inside, it is divided, as in Praat. Edges closer than 0.1 ms to those of the change are the same.
- **Undo.** The steps are the document; the engine keeps beside the sound only the samples that each step replaced, up to 128 MB. A cut or a paste stores what it removed, a change
  of the whole recording all of its samples. What no longer has room is made again from the opened recording.
- **Memory and time.** Of a recording of 10 minutes (44.1 kHz, 212 MB of samples) each of two workers has one copy, and the opened one stays as a file. A cut in the middle takes
  0.09 s, undo and redo too; a band filter of everything 2.2 s, and noise reduction 1.7 s for each minute, during which drawing goes on.

## 4. More measurements (`voice`; MFCC comes from `align`)

- LTAS: slope between bands, spectral tilt, trend line, pitch-corrected LTAS. Spectrum: energy and density of a band, difference between two bands, nearest peak.
- MFCC, bark and mel spectrograms and the cochleagram: to choose instead of the spectrogram, and as CSV.
- Glottal-to-noise excitation ratio.
- In Analyze's panel under More, in Batch as columns to choose, and on the command line. The panel stays short: nothing is added to what is open at first.

## How the document holds all this (`web`)

**One history of whole documents.** Today a document has settings, tiers, and the points of Edit, and Undo goes back to the older object. It gets four more fields, all plain data:
the steps on the sound with their sources, the pitch edits, the pulse edits, and the channel that is analysed. Everything in a document belongs to *its* sound: a step
on the sound makes one new document in which the tiers, the corrections and the selection already have their new times. So nothing has to be reversible, and Undo brings back
lost labels and corrections exactly. The recording on the screen is `edit(opened, steps)`; without steps it is the opened one itself. A step first computes everything and then
changes the recording, the document and the selection together; steps wait for each other.

**Saved.** The browser keeps the opened audio once, the document, and now also its last 100 older versions, so that Undo works after a reload; parts that did not change are stored
once. Other files that were pasted or appended are kept like recordings and removed when no document needs them.

**What follows a step on the sound**

| | |
|---|---|
| Tiers | `followEdit`; a paste brings the labels that were copied. The notice names what a cut removed: "2 labels removed: ey, k", with Undo |
| Pitch corrections | The document keeps each correction as it was made, with its time and frequency; a step only moves the times (`followTimes`). What fits the analysis of the moment is derived from that (`fitPitchEdits`): the nearest frame, if it has a candidate within 5 % of the frequency; voiceless ones go by time alone. This holds on both sides of a cut, and is the same path as for a change of settings. Corrected frames keep their mark. Those that found no candidate, mostly beside the cut, are counted: "2 of 31 corrected frames could not be kept", with Undo. Inside a stretch that was silenced or reversed they are dropped. Smooth, Interpolate and Kill octave jumps are made again on the new contour |
| Pulse corrections | The same with times; a removed pulse is the one within a quarter of a period |
| Edit's points for pitch, duration and formants | They become a step themselves, before the new one: "Change pitch and duration", "Move formants". So the sound is edited as it was heard, and the chain is in the order in which the person worked. Edit then starts again with the points of the new sound. A button, Apply to the sound, does the same on purpose, and Analyze then shows the result |
| Selection, view | The cursor stands at the cut; a paste is selected; the visible part stays |

Why points are not carried over instead: formant points belong to one analysis, and against the new one all of them would differ a little, so the whole sound would change.
The cost: after a step, earlier points can only be changed by Undo, and pitch that is edited twice is resynthesised twice, as in Praat.

**Settings.** A change of pitch or voice settings loses no correction. The panel says how many do not fit the analysis now; with the old settings they are back. If there are pitch corrections, Edit starts from the
corrected contour, not from its own analysis.

**Copy and paste** also go from one recording to another: the clipboard holds a recording, its steps and a range, and the labels there.

**Edit, Sound** lists the steps in words ("Cut 1.224–1.387 s"); the last one can be undone there. The opened file is never written.

## Not in this release

Synthesisers, further file formats, recordings too long for memory, and what GAPS.md lists under E.
