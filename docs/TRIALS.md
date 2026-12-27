# Trials: checking formants for a whole session

A separate page of the site (`trials.html`, "Trials" in the menu) for experiments with hundreds of short trials, such as
altered-feedback sessions recorded with Audapter. It covers the offline formant analysis that the Speech Motor Neuroscience Group
at UW-Madison describes in its public lab manual ([general analysis guide](https://kb.wisc.edu/smng/89601),
[check_dataVals](https://kb.wisc.edu/smng/81114)) and does in MATLAB with `free-speech` and `wave_viewer`. It reads and writes the
same files, so a lab can use it for one step and carry on with its own scripts. Independent of the lab; not endorsed by it.

## The procedure today, and here

| Today | Here |
|---|---|
| Load `expt.mat`; run commands for each step and each participant | Drop the session folder. Everything that can be computed is computed at once |
| Listen to every trial, ten at a time; mark wrong words, coughs, cut-offs | The same listening, faster: play all without the silences, the word shown, one key marks the trial just heard. Trials unlike the speaker's other repetitions are pointed out |
| Per vowel: try LPC orders on 10 to 20 trials until the tracks look right | Every order is already computed on every trial. The recommended one is shown beside its neighbours on the same trials; one key accepts |
| `waverunner` applies the settings to all trials: minutes | Nothing to run |
| Open every trial; change pre-emphasis, or move the vowel's edges with user events | Only trials with a stated reason for doubt, worst first. The likely fixes are already computed and drawn; choose one by number, or drag an edge |
| `check_dataVals`; fix; `reload_dataVals`; repeat | The same checks are always current; a fixed trial leaves the list by itself |
| Look for outliers among the good trials | All trials in the vowel plane and along the session; click one to open it |
| "Overwrite?" prompts, whose right answer depends on the step | Never asked: originals are not changed; results are saved separately |
| Note progress in a spreadsheet | Progress is visible and saved; every decision is recorded with who made it, the software or a person |

## What must hold

1. **Same numbers as the lab's tools.** With the same settings and marks, tracks and `dataVals` equal those of `wave_viewer` and
   `free-speech` (Burg by Praat; ceiling 5500 Hz; order / 2 formants; 72 ms window, 3 ms step; pre-emphasis; 16-bit rounding; amplitude
   threshold; `gen_dataVals_from_wave_viewer`). Checked against their own code run in Octave.
2. **One order per participant and vowel**, as the manual asks. A single trial is fixed by pre-emphasis or edges, or marked bad.
3. **Suggestions are only suggestions.** Nothing is excluded or changed without a person, except by an explicit "accept all recommended". Each
   suggestion says why in one line, and its measured reliability is on the page about the method.
4. **Unusual is not wrong.** A trial that differs is shown, never removed; in these experiments change is the result.
5. **Blind to condition while checking.** Condition and shift are hidden during review, so that they cannot sway a decision; an overview
   by condition opens on demand and says that it unblinds.
6. **No data leaves the browser.** Work is saved in the browser and survives a crash.

## One screen

- **Left: progress and lists.** Steps in order, with counts: Listen, LPC order (per vowel), Check, Overview, Save. Each is available at
  any time. Under Check, the reasons as groups (jump in F1, no speech, short vowel, edge uncertain, unlike the others, ...); a trial counts
  once, under its main reason.
- **Middle: the trial.** Waveform and spectrogram with the tracks and the vowel's edges; the alternatives beside it, small and
  numbered. Next to them the same word's other trials, faint, for comparison.
- **Right: the vowel plane**, all trials of this vowel, this one marked.
- **Keyboard first:** Space plays, Enter does what the blue button says: choose the fix, if one takes the stated doubt away, then accept it; accept the trial as it is, if none does; mark as bad, where there is no speech. A accepts as it is, 1-9 choose an alternative, B marks bad, arrows move, Z undoes. All also by mouse and touch.

A decision that applies to many trials for one reason is offered once.

## Speed

Burg's recursion passes through every lower order on its way to the highest, so all orders cost little more than one; trials are independent, so
all cores are used. Target for 270 trials of 1.5 s, all orders from 7 to 20: first trial visible in 1 s, all done in 5 s on 4 cores; any change to
a trial's settings redrawn within 50 ms; next trial within one frame. One core stays usable: the visible trial and vowel first.

## Files

Read: `expt.mat` and `data.mat` (MATLAB v5 and v7; v7.3 if it can be done cleanly, otherwise say how to save as v7), an existing `trials/` folder,
`temp_trials/`, or a folder of WAV files with a CSV or TextGrids. Files are untrusted input.
Write, into a new folder or a zip: `trials/<n>.mat`, `wave_viewer_params.mat`, `dataVals.mat`, a CSV with one row per trial, and a log of the
decisions and settings.

## Where a session comes from

One interface, `SessionFolder` in web/src/files/: list the files with paths and sizes, read one (whole or a part), and, where possible, write.
The page and the engine know only this interface. Behind it:

| Source | Read | Write |
|---|---|---|
| A folder on disk, chosen or dropped, in browsers with File System Access (Chrome, Edge) | files are read when needed | into a new subfolder `parla-<date>` of the same folder, after the browser's own permission prompt |
| The same in other browsers (folder input or drop) | yes | as a zip to download |
| A zip file on disk | yes | as a zip to download |
| A zip on the web, `#session=<address>` | yes, if its server allows it (CORS) | as a zip to download |

- The bundled example is such a zip, at a fixed address on this site, and takes exactly this path. "Save a copy to a folder" puts it on disk, so that
  the whole round trip, with files written beside the originals, can be tried.
- A folder is remembered, so that work resumes after a restart with one permission click. Existing files are never replaced or deleted.
- A folder holding several sessions shows a list of them with their progress.
- A session from an address is opened only after a question that names the server. Zips are untrusted: limits on the number of files and the
  unpacked size, and no path outside the session.

## Example session

One participant's complete session (about 200 to 300 trials), that anyone can open from the menu: either real recordings that are public
and may be redistributed, or generated ones. It is loaded only when asked for. It has a normal design (baseline, ramp, hold, washout),
several words, natural variation, and errors of the usual kinds at a realistic rate. If generated, the page says so, and what was
planted can be compared with one's own decisions after finishing.

## Sources that may be used

`free-speech` (MIT) may be ported with credit. `wave_viewer` states GPL version 2 without "or later": reproduce its documented behaviour, do not
copy or translate its code. The methods here (choice of the LPC order,
vowel edges, doubts, fixes) were written and measured for this project. Nothing from private lab code or unpublished
lab pages; link to the public manual, do not quote it at length.
