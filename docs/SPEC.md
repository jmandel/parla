# Parla specification

Parla does the core work of Praat (measure, annotate and modify recorded speech) as a Rust library,
a command-line tool and a web app. The algorithms are Praat's, ported from the 7.0.04 source and
checked against that version. The interface is new.

Licence: GPL-3.0-or-later, because the engine is derived from Praat. Ported files credit Praat's authors.

## Scope

In the first version:

| Area | Functions |
|---|---|
| Recordings | open WAV, AIFF, FLAC, MP3, OGG, M4A; record from the microphone; export WAV |
| Pitch | filtered and raw autocorrelation, filtered and raw cross-correlation; statistics in Hz, mel, semitones, ERB |
| Formants and vowels | all of Praat's methods, automatic ceiling, the vowel plane, making and changing vowels: [VOWELS.md](VOWELS.md) |
| Intensity, harmonicity | Praat's intensity and HNR (ac, cc) |
| Voice quality | pulses, jitter, shimmer, voice report, CPPS |
| Spectra | spectrogram, spectrum of a selection, spectral moments, LTAS |
| Annotation | interval and point tiers, TextGrid read and write |
| Modification | pitch and duration changes by overlap-add |
| Output | CSV, TextGrid, WAV, PNG, an equivalent Praat script |

What is missing beside Praat is listed in [GAPS.md](GAPS.md).

Not planned: Praat's scripting language, the picture window, articulatory and full Klatt
synthesis, listening experiments, statistics and neural networks, Optimality Theory, EEG.

## Differences from Praat, on purpose

1. **One recording, one workspace.** No list of intermediate objects and no "To Pitch…" steps. Opening
   a recording shows it; analyses are layers that are on or off.
2. **Zooming never changes a number.** Praat's editor analyses only the visible part, so values can
   depend on the zoom. Parla analyses the whole recording once and every view and measurement reads
   that one result. This equals running Praat's analysis commands on the whole Sound.
3. **Settings apply immediately** and are shown beside the result they affect.
4. **Undo and redo everywhere**, standard shortcuts, and work saved automatically in the browser.
5. **Undefined values are shown as "–"**, never as 0 or a made-up number.
6. **Voice quality has its own pitch analysis**: raw cross-correlation, which Praat recommends for voice research, with
   the floor, ceiling and thresholds in the voice settings (75 to 600 Hz at first). Pulses, jitter, shimmer, voice breaks,
   unvoiced frames and HNR all come from that one analysis, so its method and limits always belong together. Praat's editor
   uses whichever pitch method is on display and warns that several measures "will be incorrect" with the default one.

## Architecture

    crates/parla-core   analysis; no I/O, no wasm dependencies
    crates/parla-cli    `parla` command: analyses to CSV or JSON
    crates/parla-wasm   thin wasm-bindgen layer over parla-core
    crates/parla-align  the same for aligning texts: a module of its own, loaded when it is used
    crates/parla-transcribe  the same for finding words, with the recogniser in third_party/tinyasr
    crates/parla-mfa    the alignment of the Montreal Forced Aligner, with its layer for the web app
    crates/parla-espeak eSpeak NG (third_party/espeak-ng, C++) for the command line
    web/                Bun + React + TypeScript; canvas drawing; static files, no server
    parity/             recordings, Praat scripts and Praat's answers

- Recordings never leave the browser.
- Analyses run in a Web Worker. The interface never waits on one.
- Numbers shown in the app come only from parla-core. TypeScript formats and draws; it does not analyse.

## Engine contract

Rust signatures are in `crates/parla-core/src`; settings and defaults are defined there and nowhere
else (the web app asks the engine for them). `web/src/engine/types.ts` mirrors this:

```ts
// Every call goes through the worker. Settings types mirror the Rust structs (camelCase).
interface Axis { xmin: number; xmax: number; nx: number; dx: number; x1: number }

interface Engine {
  defaults(): Promise<DefaultSettings>;                // {pitch:{filteredAc,rawAc,filteredCc,rawCc}, formant, intensity, harmonicity, spectrogram, cpps, voice}
                                                       // Settings, as passed to measure, is the same with one PitchSettings as pitch
  open(bytes: ArrayBuffer): Promise<RecordingInfo>;    // {id, sampleRate, channels, duration}
  openSamples(channels: Float32Array[], sampleRate: number): Promise<RecordingInfo>; // microphone
  close(id: number): Promise<void>;
  peaks(id, channel, from, to, columns): Promise<Float32Array>;       // min,max pairs
  samples(id, from, to): Promise<Float32Array[]>;                     // playback
  spectrogram(id, settings, from, to): Promise<{time: Axis; frequency: Axis; db: Float32Array}>;
  pitch(id, settings): Promise<{axis: Axis; hz: Float64Array; strength: Float64Array}>;     // NaN = voiceless
  formants(id, settings): Promise<{axis: Axis; perFrame: number; hz: Float64Array; bandwidth: Float64Array; intensity: Float64Array}>; // NaN = absent; one intensity per frame
  intensity(id, settings): Promise<{axis: Axis; db: Float64Array}>;
  spectrum(id, from, to): Promise<{axis: Axis; db: Float64Array; moments: SpectralMoments | null}>;
  ltas(id, bandwidth, from, to): Promise<{axis: Axis; db: Float64Array}>;
  measure(id, settings: Settings, from, to): Promise<Measurements>;   // everything in the panel; from == to: values at the cursor
  resynthesise(id, settings, pitch: TierPoint[], duration: TierPoint[]): Promise<RecordingInfo>;
  pitchPoints(id, settings, stylise: number | null): Promise<TierPoint[]>;
  simplifyPoints(points: TierPoint[], semitones: number): Promise<TierPoint[]>;   // stylise points already edited
  encodeWav(id, from, to): Promise<{bytes: Uint8Array; clipped: number}>;
  parseTextGrid(bytes: ArrayBuffer): Promise<TextGrid>;
  writeTextGrid(grid: TextGrid): Promise<string>;
}
```

`spectrogram` for part of a recording returns exactly the frames the whole-recording analysis would
have there, using samples outside the range where a window needs them, so adjacent tiles join.

Whole-recording results are cached in the engine by recording and settings, so `measure` and the
drawn layers always come from the same analysis. The client runs three
workers: one for opening, drawing and playback, one for analyses and what uses their results, and one for
harmonicity and CPPS, which take seconds for a long range. So drawing never waits for an analysis, and
`measure` can hand over the other values early. A newer request replaces a waiting older one of the
same method, recording and `view` (an optional last argument, see `types.ts`). Errors arrive as messages fit to show the user.

## Agreement with Praat

`parity/` holds recordings, the Praat scripts that measured them and the output. `cargo test`
compares. Tolerances, for every frame of every recording:

| Quantity | Tolerance |
|---|---|
| Number and times of frames | exact count, 1e-9 s |
| Voiced or voiceless decision | identical |
| Pitch | 1e-6 relative |
| Formant frequency; bandwidth | 1e-6; 1e-5 relative |
| Intensity, spectrum, LTAS, spectrogram | 1e-6 dB (within 100 dB of the maximum) |
| Harmonicity | 1e-5 dB |
| Pulses | same count, 1e-7 s |
| Jitter, shimmer, H1−H2, CPPS | 1e-5 relative (CPPS 1e-4 dB) |
| Resynthesised samples | 1e-6 of full scale |
| TextGrid | same content after a round trip through Praat |
| Words and phones aligned with a text ([WORDS.md](WORDS.md)) | same labels, 1e-9 s; MFCC and distances: the same bits |

Standard deviation of pitch is compared with 1e-6 of the pitch, since that is the error it inherits.

Natively every frame of the recordings in `parity/audio` is compared, without exceptions. A review with 51 other recordings and some
12 million values (`parity/review`) found one kind beyond the tolerance: 3 of 25,212 frames of the "very accurate" filtered
cross-correlation, by up to 3e-6, in which Praat's own value changes with the loudness.

**In WebAssembly** the same comparisons run with the same tolerances, and nothing is left out there either. That needs the same sin, cos and
exp as Praat: a few frames next to digital silence, and some of the robust method and of the covariance method in louder frames, amplify the
last digit until it is visible. WebAssembly's own functions differ from the C library that Praat uses in the last digit of 3 to 10% of the values,
and even functions that always give the nearest number differ from it in 0.1%, which was too much: with them, 1100 of 70,000 formants of
the methods beside Burg still differed. So `crates/parla-core/src/elementary.rs` has the functions of that library itself (glibc 2.40, with a
single rounding of `a * b + c` as on processors with that instruction), and a test compares 2.4 million of their values bit for bit. Rust uses
the library directly on Linux; everywhere else these take its place. On a processor without that instruction (before 2013), Praat itself gives
the other values.

The comparisons must also pass without AVX instructions, since browsers do not have them.

A tolerance is changed only with the reason recorded here. A mismatch is
investigated to its cause; a test is never loosened, skipped or narrowed to make it pass.

Known differences, besides those on purpose:

- A TextGrid with overlapping intervals (by more than 1e-9 s), or with numbers such as `100%`, `0.5s` or `0x1`, is refused with an explanation;
  Praat reads it. Of two points at the same time Praat drops one; both are kept here.
- A recording without glottal pulses has 0 pulses; Praat's report says 1.
- Harmonicity by cross-correlation needs at least 1 period per window; Praat accepts less.
- Where a frame is digitally silent, Praat's cochleagram is undefined, and with forward masking so is all that follows. Here it is 0 phon there.
- The glottal-to-noise excitation ratio of a stereo recording is that of the mean of its channels. Praat flattens the spectrum of the first
  channel only and mixes it with the other as it is.
- Settings that would take hours or all memory are refused, for example formant ceilings above 200 kHz.

## Web app

One window with four modes: **Analyze**, **Vowels** ([VOWELS.md](VOWELS.md)), **Edit**, **Batch**.

**Analyze.** From top to bottom: overview strip of the whole recording with the visible part marked;
waveform; spectrogram with pitch, formants and intensity drawn over it; annotation tiers; time axis.
All share one time axis. On the right, one panel: measurements for the selection (or the cursor),
then the settings of the visible layers, collapsed.

- Drag to select, drag an edge to adjust, click to place the cursor.
- Space plays the selection, or from the cursor; Escape stops. Ctrl/Cmd+Z, Shift+Ctrl/Cmd+Z.
  Ctrl/Cmd+wheel or pinch zooms at the pointer; wheel scrolls. Ctrl/Cmd+O, Ctrl/Cmd+S.
- Speaker setting (adult male, adult female, child) sets the formant ceiling: 5000, 5500, 8000 Hz. It is in the heading of
  the formants, with an automatic ceiling as the fourth choice ([VOWELS.md](VOWELS.md)). A ceiling chosen for a selection changes the
  formants of that stretch and no others. A line there says when more than a fifth of the measured frames are voiceless.
- Formant dots are hidden in frames more than 30 dB below the loudest frame of the whole recording (Praat's
  "dynamic range", but independent of the zoom). This affects drawing only, not measurements or exports.
- Annotating: Enter adds a boundary at the cursor or around the selection; double-click edits a
  label; drag a boundary (Shift moves aligned boundaries in all tiers); Tab goes to the next interval.
- Export: measurements CSV, tracks CSV, TextGrid, selection as WAV, view as PNG, Praat script.

**Edit, Pitch and duration.** Pitch points over the waveform: drag, add, delete, shift or scale a selection,
simplify; a duration track beneath. Play the original or the result; save the result as WAV.

**Edit, Formants.** F1 to F5 as lines over the spectrogram, with the same gestures. A selection moves as a whole; its
medians can be typed. The points keep the settings of the analysis that they come from. Pitch, duration and formants give one
result; when only formants were moved, there is no overlap-add, and the sound outside the edit stays as it was.

**Batch.** Add many recordings and optional TextGrids with matching names; choose measurements and
whether to measure whole files or labelled intervals of a tier; one table; export CSV. Files that
fail stay in the table with the reason.

Design rules:

- Plain and dense. Standard phonetics terms. No cards, taglines, tours or decoration.
- Layers differ by lightness and shape, not only hue: pitch a solid line, formants dots, intensity a
  dashed line. Usable with red-green colour deficiency. Light and dark themes.
- Works at 320 px wide with large text; every action reachable by touch and by keyboard.
- Empty state: open, record, or load the bundled example. The example is synthetic and says so.

## Speed

Targets for a 60 s, 44.1 kHz mono recording, default settings, in the browser on a laptop with 4 or more cores, counted
from opening the file:

| | Target |
|---|---|
| App ready, from cache | 500 ms |
| Waveform | 200 ms |
| Spectrogram of the visible part | 300 ms |
| Pitch, formants and intensity drawn | 700 ms |
| Harmonicity, voice report | 1 s |
| CPPS | 2 s |
| A changed setting redrawn | 500 ms |
| New selection measured, analyses already done | 50 ms |
| Scrolling and zooming | 60 frames per second |

Two means, in this order: a faster algorithm or less waste on one core, then several cores. Neither may change a result.

**One core** has its own targets, because phones, old laptops and batch work depend on it, and several cores must not hide
waste. Computing time in WebAssembly on the development machine (Ryzen 3600), one thread, same recording:

| | At first | Target |
|---|---|---|
| Pitch, filtered ac (default) | 0.7 s | 0.35 s |
| Pitch, filtered cc | 1.3 s | 0.6 s |
| Formants | 1.2 s | 0.6 s |
| Harmonicity, cc (default) | 2.0 s | 0.7 s |
| Harmonicity, ac | 3.5 s (native) | 1.2 s |
| CPPS | about 7.5 s | 2.5 s |
| Intensity; spectrogram | 0.08; 0.15 s | no slower |

A target that proves out of reach is reported with the profile that shows why.

**Several cores.** Frames are independent, so a slow analysis is prepared once, divided into self-contained jobs, and finished once:

    let plan = Plan::new(&sound, &settings)?;     // once: axis, filtering or resampling, global peak
    let job: Vec<f64> = plan.job(range);          // a few numbers, then only the prepared samples that these frames touch
    let part: Vec<f64> = compute(&job)?;          // a free function: the costly step; needs neither plan nor recording
    let result = plan.finish(&parts)?;            // parts in order of time; e.g. the best path through the pitch candidates

Sample positions come from the whole axis and the original frame number, so every division gives bit-identical results, and a
test shows it. `compute` checks its input and never panics. `analyse()` runs the same inner loop, natively on
`std::thread::scope` threads and on borrowed samples. An analysis in which frames depend on each other (smoothing in CPPS)
has more than one such stage, or jobs with overlapping frames. The automatic formant ceiling has three: the recording is resampled for
each ceiling (one job for each), then come the formants with each ceiling, then how smooth they are around each frame, for the path
finder. Of a long recording, a few ceilings are done at a time. A person's choice for a range needs none of them again.

In the browser a pool of workers runs jobs and holds no recordings. Resampling for formants and CPPS is a job too,
beside the filter for pitch in the analysis worker; recordings over 6 minutes are prepared one after the other to save memory. This needs no shared memory, so the app runs on any static
host. Work for the visible part comes first where the result allows it.

## Release

A public repository, `jmandel/parla`, and a GitHub Pages site: a start page with demos, the app, and Trials. Simple and
powerful: nothing on the first screen that a user does not need, and everything reachable within two steps.

**Microphone.** One press starts recording; one stops it and shows the analysed result.
- Echo cancellation, noise suppression and automatic gain are off, since they alter the voice. If the browser keeps one on, say so.
- While recording: time, input level with a clipping mark, and the live waveform, spectrogram and pitch of the last seconds. The live
  picture is a preview; all numbers come from the analysis of the finished recording.
- A choice of input device when there is more than one. Clear words when permission is refused or there is no microphone.
- The recording is saved in the browser at once, can be saved as WAV, and is never sent anywhere.

**Samples.** A short menu of recordings that each show something: natural speech by a woman and by a man with phone and word
labels, a sustained vowel, a creaky voice, and a set for Batch. Each has its source and licence, and says whether it is natural
or synthetic. Only material whose licence clearly allows redistribution.

**The rest.** Works offline after the first visit and can be installed. A link can open a sample directly. A short About page: what it does,
how it compares with Praat (measured, with the known differences), keyboard shortcuts, privacy, licences and credit to Praat's
authors. README with a real screenshot, how to build, the command line, and how the comparison with Praat works. Icon and link
preview. Accessible by keyboard and screen reader.

Published when: the speed targets are met or the shortfall is explained; every test passes, native and in WebAssembly; an independent
review of the numbers and of the app has been dealt with; the deployed site has been used on a desktop and at phone size.
