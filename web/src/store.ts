// One external store, so that canvases can redraw while scrolling without re-rendering the whole tree.
import { useSyncExternalStore } from "react";
import type {
  CeilingCandidates, DefaultSettings, FormantData, FormantGrid, IntensityData, LtasData, Measurements, MoreMeasurements, PitchCandidates, PitchCorrection, PitchData, PitchEdits, PitchUnit, PulseData, PulseEdits, RecordingInfo, SpectrumData, TierPoint, VocalTract,
} from "./engine/types";
import type { Doc, FormantEdit } from "./doc/doc";
import type { History } from "./doc/history";
import type { Range, View } from "./view/timeline";
import { wholeView } from "./view/timeline";

export type Mode = "analyze" | "vowels" | "edit" | "batch";
export type Layer = "spectrogram" | "pitch" | "formants" | "intensity";

export interface Recording {
  /** The sound as it is now, with all steps of the document. */
  info: RecordingInfo;
  /** What is analysed: the same, or one channel of it. Formants are moved in all channels, so Edit finds them in `info`. */
  analysed: RecordingInfo;
  /** As it was opened; without steps, the same as `info`. */
  opened: RecordingInfo;
  /** Identifies the audio in storage. */
  key: string;
  name: string;
  /** For the bundled recordings. */
  origin?: Origin;
}

/** Where a bundled recording comes from. */
export interface Origin {
  sample: string;
  natural: boolean;
  source: string;
  licence: string;
}

/** An entry of samples/index.json: one recording, or several for Batch. */
export interface SampleEntry {
  id: string;
  title: string;
  file?: string;
  textGrid?: string | null;
  files?: { file: string; textGrid: string }[];
  /** For Batch: the tier whose labelled intervals are measured. */
  tier?: string;
  speaker: "adultMale" | "adultFemale" | "child";
  pitchFloor?: number;
  natural: boolean;
  source: string;
  licence: string;
  shows: string;
}

/** A value computed by the engine for some input; the old value stays while a new one is computed. */
export interface Result<T> {
  value: T | null;
  error: string | null;
  pending: boolean;
}
export const nothing = { value: null, error: null, pending: false };

/** What is selected in the tiers: an interval or point, or one boundary. */
export interface TierFocus {
  tier: number;
  item: number;
  /** Index into `marks(tier)` when a boundary or point is selected. */
  mark: number | null;
}

/** What the points of a line stand for; a number is a formant, 0 = F1. */
export type PointKind = "pitch" | "duration" | number;

/** The point that was clicked last. */
export interface PointFocus {
  kind: PointKind;
  index: number;
}

export interface Recent {
  key: string;
  name: string;
  opened: number;
  duration: number;
}

export interface Playing {
  /** "vowel": a token or a synthetic vowel, in Vowels; "source": the voice without its formants. */
  what: "original" | "result" | "vowel" | "source";
  /** Start in the time of the thing that plays. */
  from: number;
}

/** The formants themselves, which are lines if they are tracked. */
export interface ShownFormants extends FormantData {
  tracked: boolean;
  /** Dots behind the lines: all formants that were found, or with Audapter's method those of Praat. */
  behind: FormantData | null;
  /** Why the recording cannot be tracked. The formants are then those of `behind`, and there are no lines. */
  refused: string | null;
}

export interface State {
  defaults: DefaultSettings | null;
  mode: Mode;
  /** What the Edit mode shows. */
  editing: "pitch" | "formants" | "sound";
  recording: Recording | null;
  history: History<Doc> | null;
  view: View;
  /** null: nothing is selected and measurements describe the whole recording. */
  selection: Range | null;
  focus: TierFocus | null;
  editingLabel: boolean;
  point: PointFocus | null;
  layers: Record<Layer, boolean>;
  unit: PitchUnit;
  spectrumOpen: boolean;
  /** What is corrected by hand, in Analyze. */
  correcting: "pitch" | "pulses" | null;
  spectrumType: "spectrum" | "average" | "prediction";
  /** Bands and slopes of the spectrum are shown. */
  moreSpectrum: boolean;
  /** The long range for which the glottal-to-noise excitation ratio was asked for; short ones have it at once. */
  gneFor: string | null;
  /** The slopes of the pitch are shown. */
  morePitch: boolean;
  /** The minimum, maximum and slope of the formants are shown. */
  moreFormants: boolean;
  /** The ceilings for the selection are shown. */
  ceilingsOpen: boolean;
  /** All rows of the voice report, not only the common ones. */
  moreVoice: boolean;
  settingsOpen: boolean;
  /** For labelling words: eSpeak's code of the language, and whether the outer words keep the silence beside them, as in Praat. */
  wordLanguage: string;
  praatSilence: boolean;
  /** Finds the boundaries of words and phones, in the languages that it has. */
  aligner: "mfa" | "praat";
  /** Whether to find the words of new recordings by itself. */
  autoWords: boolean;
  /** The microphone chosen last. */
  input: string | null;
  playing: Playing | null;
  /** From 0: the channel that is heard; null = all. */
  heard: number | null;
  microphone: boolean;
  /** The name of the recording is being edited. */
  renaming: boolean;
  busy: string | null;
  error: string | null;
  notice: string | null;
  /** The notice is about something that can be taken back: Undo stands beside it. */
  offerUndo: boolean;
  recents: Recent[];
  samples: SampleEntry[];
  /** The stored recording with which the page crashed; it is offered, not opened. */
  crashedWith: Recent | null;
  /** Of the whole open recording, in Hz. */
  medianPitch: number | null;
  /** With the corrections, if there are any. */
  pitch: Result<PitchData & { edited?: Uint8Array }>;
  /** The corrections that fit the analysis, and those that do not. */
  pitchFit: Result<{ edits: PitchEdits; lost: PitchCorrection[] }>;
  pulseFit: Result<{ edits: PulseEdits; lost: number[] }>;
  /** In view. */
  candidates: Result<PitchCandidates>;
  pulses: Result<PulseData>;
  formants: Result<ShownFormants>;
  intensity: Result<IntensityData>;
  measurements: Result<Measurements>;
  spectrum: Result<SpectrumData>;
  ltas: Result<LtasData>;
  trend: Result<LtasData>;
  more: Result<MoreMeasurements>;
  gne: Result<MoreMeasurements>;
  /** Linear prediction at the cursor or in the middle of the selection. */
  tract: Result<VocalTract>;
  /** How well each formant ceiling fits the selection. */
  ceilings: Result<CeilingCandidates>;
  /** Pitch points of the unedited recording, for the Edit mode. */
  points: Result<TierPoint[]>;
  /** Formants of the unedited recording, for the Edit mode. */
  grid: Result<FormantGrid>;
  /** The recording made with the edited formants, once somebody asked for the result. */
  changed: { id: number; edit: FormantEdit } | null;
  /** The formants measured there, with the settings of the points. */
  changedGrid: Result<FormantGrid>;
}

export const initialState: State = {
  defaults: null,
  mode: "analyze",
  editing: "pitch",
  recording: null,
  history: null,
  view: wholeView(1),
  selection: null,
  focus: null,
  editingLabel: false,
  point: null,
  layers: { spectrogram: true, pitch: true, formants: true, intensity: false },
  unit: "hertz",
  spectrumOpen: false,
  correcting: null,
  morePitch: false,
  moreSpectrum: false,
  gneFor: null,
  spectrumType: "spectrum",
  moreFormants: false,
  ceilingsOpen: false,
  moreVoice: false,
  settingsOpen: false,
  wordLanguage: "gmw/en-US",
  praatSilence: false,
  aligner: "mfa",
  autoWords: true,
  input: null,
  playing: null,
  heard: null,
  microphone: false,
  renaming: false,
  busy: null,
  error: null,
  notice: null,
  offerUndo: false,
  recents: [],
  samples: [],
  crashedWith: null,
  medianPitch: null,
  pitch: nothing,
  pitchFit: nothing,
  pulseFit: nothing,
  candidates: nothing,
  pulses: nothing,
  formants: nothing,
  intensity: nothing,
  measurements: nothing,
  spectrum: nothing,
  ltas: nothing,
  trend: nothing,
  more: nothing,
  gne: nothing,
  tract: nothing,
  ceilings: nothing,
  points: nothing,
  grid: nothing,
  changed: null,
  changedGrid: nothing,
};

export class Store<T extends object> {
  private listeners = new Set<(next: T, previous: T) => void>();
  constructor(private state: T) {}
  get = (): T => this.state;
  set = (change: Partial<T> | ((s: T) => Partial<T>)): void => {
    const patch = typeof change === "function" ? change(this.state) : change;
    const previous = this.state;
    if (Object.entries(patch).every(([k, v]) => Object.is(previous[k as keyof T], v))) return;
    this.state = { ...previous, ...patch };
    for (const f of [...this.listeners]) f(this.state, previous);
  };
  subscribe = (f: (next: T, previous: T) => void): (() => void) => {
    this.listeners.add(f);
    return () => this.listeners.delete(f);
  };
}

export const store = new Store<State>(initialState);

/** `select` must return a value that is stable while its input is unchanged. */
export function useApp<U>(select: (s: State) => U): U {
  return useSyncExternalStore(store.subscribe, () => select(store.get()));
}

export const useDoc = (): Doc => useApp((s) => s.history!.present);
