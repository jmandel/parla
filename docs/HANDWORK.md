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

## 4. More measurements (`voice`; MFCC comes from `align`)

- LTAS: slope between bands, spectral tilt, trend line, pitch-corrected LTAS. Spectrum: energy and density of a band, difference between two bands, nearest peak.
- MFCC, bark and mel spectrograms and the cochleagram: to choose instead of the spectrogram, and as CSV.
- Glottal-to-noise excitation ratio.
- In Analyze's panel under More, in Batch as columns to choose, and on the command line. The panel stays short: nothing is added to what is open at first.

## How the document holds all this (`web`)

Proposed on 27 December; the parts marked * need a change in the contract.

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
| Pitch corrections | Each correction has a time and a frequency.* Its time moves with `followTimes`, then it goes to the nearest frame of the new analysis if that has a candidate within 5 % of its frequency.* This holds on both sides of a cut, and is the same path as for a change of settings. Corrected frames keep their mark. Those that found no candidate, mostly beside the cut, are counted: "2 of 31 corrected frames could not be kept", with Undo. Inside a stretch that was silenced or reversed they are dropped. Smooth, Interpolate and Kill octave jumps are made again on the new contour |
| Pulse corrections | The same with times; a removed pulse is the one within a quarter of a period* |
| Edit's points for pitch, duration and formants | They become a step themselves, before the new one: "Pitch and duration changed", "Formants moved".* So the sound is edited as it was heard, and the chain is in the order in which the person worked. Edit then starts again with the points of the new sound. A button **Apply** does the same on purpose, and Analyze then shows the result |
| Selection, view | The cursor stands at the cut; a paste is selected; the visible part stays |

Why points are not carried over instead: formant points belong to one analysis, and against the new one all of them would differ a little, so the whole sound would change.
The cost: after a step, earlier points can only be changed by Undo, and pitch that is edited twice is resynthesised twice, as in Praat.

**Settings.** A change of pitch or voice settings keeps the corrections that still fit, and says how many do not, with Undo. If there are pitch corrections, Edit starts from the
corrected contour, not from its own analysis.

**Copy and paste** also go from one recording to another:* the clipboard holds a recording, its steps and a range, and the labels there.

**Edit, Sound** lists the steps in words ("Cut 1.224–1.387 s"); the last one can be undone there. The opened file is never written.

## Not in this release

Synthesisers, further file formats, recordings too long for memory, and what GAPS.md lists under E.
