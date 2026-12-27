// The contract between the Trials page and its engine (docs/TRIALS.md). Times are in seconds, frequencies in Hz.
// Undefined values are null, or NaN in a typed array. `trial` is always the lab's trial number (from 1), which is
// the index in data.mat, the name of trials/<n>.mat and `token` in dataVals.
//
// The page owns every decision (`Settings`); the engine keeps recordings and analyses, and never changes a setting.
// So undo is putting back an older `Settings`, and saving the work is saving one plain object.

import type { Axis } from "../../engine/types";
import type { SessionFolder } from "../../files/types";
export type { Axis };

/** A call was cancelled, replaced by a newer one of the same kind, or its session was closed. Show nothing. */
export class CancelledError extends Error {
  override name = "CancelledError";
}

export interface CallOptions {
  /** Takes the call back. */
  signal?: AbortSignal;
}

// ---- Opening ----

export interface OpenOptions extends CallOptions {
  /** Which session, when the folder holds several (`SeveralSessionsError.sessions`). */
  session?: string;
  onProgress?: (progress: OpenProgress) => void;
}

export interface OpenProgress {
  /** Of the bytes that are read. */
  fraction: number;
  trialsFound: number;
}

/** The folder contains more than one session (say pre/ and the main phase, or many participants): ask which. */
export class SeveralSessionsError extends Error {
  override name = "SeveralSessionsError";
  constructor(
    /** Folder of each; pass one as `OpenOptions.session`. The likeliest first. */
    readonly sessions: string[],
  ) {
    super("These files contain more than one session.");
  }
}

export interface SessionInfo {
  /** Folder name, or the participant's code. */
  name: string;
  participant: string | null;
  experiment: string | null;
  date: string | null;
  /** From expt.gender. It decides which LPC orders are considered, so the person can set it: `Settings.voice`. */
  voice: Voice | null;
  sampleRate: number;
  /** In order of number. */
  trials: TrialInfo[];
  /** In order of appearance. */
  vowels: VowelInfo[];
  /** Where the recordings came from. */
  source: "data.mat" | "temp_trials" | "wav";
  /** Set if the files say that the session is simulated. Show it prominently. */
  simulated: string | null;
  /** What was missing or odd in the files, each fit to show. */
  warnings: string[];
  /** The work so far, from wave_viewer_params.mat and trials/, else the lab's defaults. Nothing suggested is in it. */
  settings: Settings;
  /** Trials that have settings, events or a bad mark in trials/. */
  alreadyChecked: number[];
}

export type Voice = "male" | "female" | "child";

export interface TrialInfo {
  trial: number;
  word: string;
  /** ARPAbet as in expt.allVowels, else the word in capitals. */
  vowel: string;
  /** Of the recording. */
  duration: number;
  /** Why there is nothing to analyse (no recording, silent, damaged file), fit to show; else null. */
  problem: string | null;
}

/** What the page needs of every trial to list them and to play them one after the other. */
export interface TrialSketch {
  trial: number;
  /** The stretch with sound, with a little air around it; coughs and other noises beside the word are inside. */
  sound: { from: number; to: number };
  /** Minimum and maximum of `sound` in 60 equal parts, full scale = 1. */
  peaks: Float32Array;
}

export interface VowelInfo {
  vowel: string;
  words: string[];
  trials: number[];
}

/** Kept apart, so that the page cannot show it by accident while someone is checking. Nothing else gives a trial's
 * condition away: no message, reason or file name does. */
export interface Conditions {
  /** Of each trial in SessionInfo.trials, in the same order. */
  condition: string[];
  /** Name of the shift, in designs that mix several; "" if none. */
  shift: string[];
  /** Planned shift of F1 and F2 (mel); null if the files do not say. */
  shiftF1: (number | null)[];
  shiftF2: (number | null)[];
}

/** The errors that were planted in a simulated session. Show them only when the work is done, else the example teaches nothing. */
export interface Planted {
  trial: number;
  /** One line, e.g. "Said \"dad\" instead of \"dead\"". */
  what: string;
  /** The formants that were synthesised (median over the middle half of the vowel), if known. */
  f1: number | null;
  f2: number | null;
  /** Whether an attentive analyst would leave the trial out. */
  exclude: boolean;
}

// ---- Settings: everything that people decide ----

export interface Settings {
  voice: Voice | null;
  /** By vowel. */
  vowels: Record<string, VowelSettings>;
  /** Only trials that differ from their vowel's settings; by trial number. */
  trials: Record<number, TrialSettings>;
}

export interface VowelSettings {
  /** LPC order; half of it is the number of formants. One per vowel, never per trial. */
  nlpc: number;
  /** ampl_thresh4voicing: formants are blank where the amplitude is lower, and without `onset` and `offset` the vowel ends there. */
  threshold: number;
  /** Normally 0. */
  preemph: number;
  window: AnalysisWindow;
}

/** wave_viewer's names: 72, 36, 18, 4 or 2 ms. The lab's manual asks for "more narrowband". */
export type AnalysisWindow = "more narrowband" | "narrowband" | "less narrowband" | "broadband" | "more broadband";

/** What is undefined follows the vowel's settings. */
export interface TrialSettings {
  bad?: boolean;
  /** Edges set by hand or accepted: the lab's "user events". */
  onset?: number;
  offset?: number;
  threshold?: number;
  preemph?: number;
  /** A person accepted the trial at these settings: it leaves the queue. */
  checked?: boolean;
  /** Only in sessions that were checked elsewhere with an order of its own for this trial. Show it as an exception. */
  nlpc?: number;
}

// ---- Results ----

/** One trial measured at some settings: what the lab's tools would give. */
export interface Measurement {
  trial: number;
  bad: boolean;
  /** The edges in use, and whether they are set or follow from the threshold. null = no vowel found. */
  onset: number | null;
  offset: number | null;
  edges: "set" | "threshold";
  /** offset - onset, as in dataVals. */
  duration: number | null;
  /** The lab's value: the median over the middle half of the vowel. */
  f1: number | null;
  f2: number | null;
  /** Median over the vowel (Hz). */
  f0: number | null;
  /** The settings that were used, after filling in the vowel's. */
  used: VowelSettings;
  /** What check_dataVals would report, or null for "good". */
  check: CheckError | null;
}

export type CheckError = "bad" | "nanF" | "early" | "short" | "long" | "jumpF1" | "jumpF2" | "fishy" | "late";

/** Formant tracks on a common time axis, for one or several LPC orders. */
export interface Tracks {
  axis: Axis;
  /** One row of `nx` frames per entry; NaN = blank (below the threshold) or absent. */
  orders: number[];
  f1: Float32Array;
  f2: Float32Array;
  /** For the picture only; the lab's files have F1 and F2. */
  f3: Float32Array;
}

/** Everything to draw one trial. */
export interface TrialView {
  measurement: Measurement;
  tracks: Tracks;
  /** wave_viewer's amplitude, one value per millisecond, to draw with the threshold. */
  amplitude: { axis: Axis; values: Float32Array };
  /** The stretch with sound, as in TrialSketch. */
  sound: { from: number; to: number };
  doubts: Doubt[];
  /** Ready fixes, best first, at most five. Empty for a trial without doubts. */
  fixes: Fix[];
}

/** One reason to look at a trial. */
export interface Doubt {
  kind: DoubtKind;
  /** One line, fit to show, e.g. "F2 jumps by 640 Hz inside the vowel". */
  reason: string;
  /** Estimated probability that the value is more than 10 % off (or that the trial should be left out), measured on
   * simulated sessions with known truth for doubts of this kind and strength. Its severity: sort and shade by it. */
  confidence: number;
}

export type DoubtKind =
  | "missing" // no formants in part of the vowel or in all of it
  | "jump"
  | "short"
  | "long"
  | "early" // speech is cut off at the start of the recording
  | "late" // ... or at its end
  | "range" // F1 outside 200 to 1100 Hz
  | "edges" // the vowel's edges are uncertain, and it matters for the value
  | "order" // the value depends strongly on the LPC order
  | "unlike" // unlike the speaker's other repetitions of the word
  | "clipped"
  | "noise"; // no clear speech, or a second sound beside the word

/** A setting that may repair a trial, already computed. */
export interface Fix {
  kind: "preemph" | "edges" | "threshold" | "bad" | "keep";
  /** One line, what it achieves, e.g. "Suggested edges: F1 663, F2 2386 Hz, as in the other trials". */
  reason: string;
  /** It takes away the doubt that is stated first, and the value is then as in the speaker's other repetitions. */
  resolves: boolean;
  /** Complete: to store as Settings.trials[trial], in place of what is there. */
  settings: TrialSettings;
  measurement: Measurement;
  /** Between the vowel's edges and 50 ms beside them; blank elsewhere. */
  tracks: Tracks;
  /** 0 to 1: how well the track agrees with a real vowel and with the speaker's other repetitions. Comparable within a trial only. */
  score: number;
}

/** The recommended LPC order of a vowel, from all its trials. */
export interface OrderSuggestion {
  vowel: string;
  nlpc: number;
  threshold: number;
  /** One line, true of the tracks as they are drawn, e.g. "F1 or F2 breaks somewhere by more than 8 % in 2 of 90 trials (order 12: 9); order 12 moves F1 by +2 % and F2 by -6 %". */
  reason: string;
  /** Estimated share of the vowel's values that are within 10 % at this order, from the tracks and the spectrum (the estimate was
   * fitted to hand-measured vowels). */
  confidence: number;
  /** Every order considered, ascending. */
  candidates: OrderCandidate[];
  /** Up to 9 trials that show what the numbers say: with jumps in the share that `jumps` states, the others from typical to unusual. */
  examples: number[];
  /** Trials that the numbers rest on; fewer than SessionInfo says while analysis goes on. */
  basedOn: number;
}

export interface OrderCandidate {
  nlpc: number;
  /** Mean estimated probability that a value at this order is right. */
  score: number;
  /** Share of trials in which F1 or F2 jumps anywhere in the vowel (between its marks, or the suggested edges if it has none), as drawn: by more than 200 Hz, or by 8 % from
   * one frame to the next. */
  jumps: number;
  /** The same for F3. */
  jumpsF3: number;
  /** Medians over the vowel's trials. */
  f1: number | null;
  f2: number | null;
}

/** All trials at the given settings, and what is left to look at. */
export interface Review {
  /** In the order of SessionInfo.trials. Trials that are not analysed yet have null. */
  measurements: (Measurement | null)[];
  /** Trials to look at, the one whose doubt matters most first. Bad trials, and trials that a person settled, are not in it. */
  queue: QueueItem[];
  /** The same trials by common cause, largest effect first. A trial can be in several. */
  groups: Group[];
  /** Trials by their check_dataVals error; one with jumps in F1 and F2 counts under F1. */
  checks: Partial<Record<CheckError, number>>;
}

export interface QueueItem {
  trial: number;
  /** The strongest first. */
  doubts: Doubt[];
  /** Probability that something is wrong, times how far the value may be off (in per cent, at most 100). */
  weight: number;
}

/** Trials that share a cause, so that one decision can settle them. */
export interface Group {
  /** Stable for the same cause, e.g. "jump F1 AE". */
  id: string;
  kind: DoubtKind;
  vowel: string | null;
  /** One line, e.g. "In 23 trials of AE the threshold cuts into the vowel". */
  title: string;
  trials: number[];
  /** What would settle all of them, if there is one thing; apply it with `applyRemedy`. */
  remedy: Remedy | null;
}

export type Remedy =
  | { kind: "vowel"; vowel: string; settings: Partial<VowelSettings>; reason: string }
  | { kind: "trials"; settings: Record<number, TrialSettings>; reason: string };

/** One trial that one kind of person or program decided about; for the log. */
export interface LogEntry {
  /** ISO 8601. */
  time: string;
  by: "person" | "software";
  /** Plain words, e.g. "accepted order 10", "marked bad", "moved onset from 0.512 to 0.530". */
  action: string;
  trial?: number;
  vowel?: string;
  /** What was suggested and why, if anything was. */
  suggestion?: string;
}

export interface OutputFile {
  path: string;
  bytes: Uint8Array;
}

export interface Progress {
  analysed: number;
  total: number;
  /** Vowels of which every trial is analysed. */
  vowelsDone: string[];
}

// ---- The engine ----

export interface TrialsEngine {
  /** Reads a session and starts analysing it in the background at all LPC orders. Closes the session before it.
   * Only the files that are needed are read, data.mat in parts. Rejects with an Error whose message is fit to show, or a
   * SeveralSessionsError. */
  open(folder: SessionFolder, options?: OpenOptions): Promise<SessionInfo>;
  /** Ends all work and frees the memory. */
  close(): void;

  /** Progress of the background analysis; also called at once. Returns a function that stops the calls. */
  onProgress(listener: (progress: Progress) => void): () => void;
  /** What the person looks at. Its trial is analysed first, then the trials in `next`, then its vowel, then the rest. */
  focus(trial: number, next?: number[]): void;

  /** Blind by default: call this only when the person asks for conditions. */
  conditions(): Promise<Conditions>;

  /** The errors planted in a simulated session; null if the session does not say. Call it only when the work is done. */
  planted(): Promise<Planted[] | null>;

  /** Calls `listener` with groups of sketches as soon as they are ready, and for those that are ready already.
   * Returns a function that stops the calls. */
  onSketches(listener: (sketches: TrialSketch[]) => void): () => void;
  /** Samples for playing and drawing the waveform, full scale = 1. */
  samples(trial: number): Promise<Float32Array>;
  /** For a picture: decibels, `frequency.nx` values per frame from 0 Hz up, `time.nx` frames. */
  spectrogram(trial: number, options?: CallOptions): Promise<{ time: Axis; frequency: Axis; db: Float32Array }>;

  /** One trial at these settings, with its doubts and fixes. Waits until the trial is analysed. Doubts that need the
   * speaker's other repetitions are complete once the vowel is done. A newer call for any trial replaces a waiting one,
   * except with `prefetch` (for the next trial in the list). */
  view(trial: number, settings: Settings, options?: CallOptions & { prefetch?: boolean }): Promise<TrialView>;
  /** The trial at these settings only: quick enough while an edge is dragged. A newer call replaces a waiting one. */
  preview(trial: number, settings: Settings): Promise<{ measurement: Measurement; tracks: Tracks }>;
  /** The trial's tracks at several orders (default: all from 7 to 20), at its other settings. */
  orders(trial: number, settings: Settings, orders?: number[]): Promise<Tracks>;

  /** The recommended order of a vowel, from the trials analysed so far. */
  suggestOrder(vowel: string, settings: Settings, options?: CallOptions): Promise<OrderSuggestion>;
  /** All trials at these settings. Call it after each decision; a newer call replaces a waiting one. */
  review(settings: Settings, options?: CallOptions): Promise<Review>;
  /** "Accept all recommended": the recommended order of each vowel, the suggested edges for vowels in which they matter in many
   * trials, and then the best fix of a trial where it is reliable.
   * It never marks a trial bad. Settings that a person or the files gave stay. */
  recommended(settings: Settings, options?: CallOptions): Promise<{ settings: Settings; log: LogEntry[] }>;

  /** The files to save: trials/<n>.mat, wave_viewer_params.mat, dataVals.mat, trials.csv, decisions.json, and a note on what they
   * are. Conditions are in dataVals and the CSV, as the lab's tools write them. */
  export(settings: Settings, log: LogEntry[], options?: CallOptions & { onProgress?: (fraction: number) => void }): Promise<OutputFile[]>;
  /** The same as one zip file. */
  exportZip(settings: Settings, log: LogEntry[], options?: CallOptions & { onProgress?: (fraction: number) => void }): Promise<Uint8Array>;
}

/** Settings with a remedy applied. */
export function applyRemedy(settings: Settings, remedy: Remedy): Settings {
  if (remedy.kind === "trials") return { ...settings, trials: { ...settings.trials, ...remedy.settings } };
  const vowel = settings.vowels[remedy.vowel];
  if (!vowel) return settings;
  return { ...settings, vowels: { ...settings.vowels, [remedy.vowel]: { ...vowel, ...remedy.settings } } };
}
