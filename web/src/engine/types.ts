// The contract between the app and the analysis engine (docs/SPEC.md).
// Settings and results mirror the Rust structs in crates/parla-core, in camelCase.
// Times are in seconds, frequencies in Hz. A value that is undefined is null, or NaN in a typed array.

/** Evenly spaced samples or frames; sample i lies at x1 + i * dx. */
export interface Axis {
  xmin: number;
  xmax: number;
  nx: number;
  dx: number;
  /** Centre of the first sample. */
  x1: number;
}

// ---- Settings. Get the defaults from Engine.defaults(); never write them in the app. ----

export type PitchMethod = "filteredAc" | "rawAc" | "filteredCc" | "rawCc";
export type PitchUnit = "hertz" | "mel" | "semitones" | "erb";

export interface PitchSettings {
  method: PitchMethod;
  /** null = automatic. */
  timeStep: number | null;
  floor: number;
  /** Ceiling for the raw methods, "top" for the filtered ones. */
  ceiling: number;
  maxCandidates: number;
  veryAccurate: boolean;
  /** Filtered methods only. */
  attenuationAtTop: number;
  silenceThreshold: number;
  voicingThreshold: number;
  octaveCost: number;
  octaveJumpCost: number;
  voicedUnvoicedCost: number;
}

export interface FormantSettings {
  /** null = automatic (a quarter of the window length). */
  timeStep: number | null;
  /** A multiple of 0.5. */
  maxFormants: number;
  ceiling: number;
  windowLength: number;
  preEmphasisFrom: number;
  method: FormantMethod;
  /** For the robust method. */
  robust: RobustSettings;
  /** null = the ceiling is fixed. Standard values are in DefaultSettings.automaticCeiling. */
  automaticCeiling: AutomaticCeiling | null;
  /** null = as found: the formants of each frame are numbered from low to high. */
  tracking: FormantTracking | null;
}

/** Praat: "burg", "keep all" (Burg with formants within 50 Hz of 0 and of the ceiling as well), "sl" and "robust". */
export type FormantMethod = "burg" | "burgKeepAll" | "splitLevinson" | "robust";

export interface RobustSettings {
  /** Samples whose prediction error is beyond this many standard deviations get less weight. */
  deviations: number;
  maxIterations: number;
  tolerance: number;
}

/**
 * Praat's FormantPath: the analysis is made with the ceilings `ceiling * exp(k * step)`, k from -steps to steps, and
 * in each frame one of them is chosen. What is drawn and measured is then the result of this, before any tracking.
 */
export interface AutomaticCeiling {
  step: number;
  steps: number;
  /** For the stress of a range and the best ceiling there (`Engine.ceilings`). */
  fit: TrackFit;
  /**
   * null = the ceiling stays fixed wherever a person did not choose, and the frames there are exactly those without
   * `automaticCeiling`. In a chosen range they are those of the analysis with that ceiling as the fixed one.
   */
  finder: PathFinder | null;
  /** Made by a person for ranges; they overrule the path finder, a later one an earlier one. */
  choices: CeilingChoice[];
}

/** Polynomials through the tracks; their misfit is the "stress". */
export interface TrackFit {
  /** Number of coefficients for F1, F2, ... Formants beyond the end of the list do not count. */
  coefficients: number[];
  power: number;
}

/** Weights are from 0 to 1. */
export interface PathFinder {
  qWeight: number;
  frequencyChangeWeight: number;
  stressWeight: number;
  ceilingChangeWeight: number;
  /** dB */
  intensityModulationStep: number;
  windowLength: number;
  fit: TrackFit;
}

export interface CeilingChoice {
  from: number;
  to: number;
  /** Index in `CeilingCandidates.ceilings`, from 0 for the lowest. */
  candidate: number;
}

export type LpcMethod = "autocorrelation" | "covariance" | "burg" | "marple" | "robust";

/** Linear prediction for the spectrum behind the formants, the vocal tract and the voice source. */
export interface LpcSettings {
  method: LpcMethod;
  order: number;
  windowLength: number;
  timeStep: number;
  preEmphasisFrom: number;
  /** The recording is resampled to twice this first, as Praat's manual advises; null = as it is. */
  maxFrequency: number | null;
  /** For Marple's method. */
  tolerance1: number;
  tolerance2: number;
  robust: RobustSettings;
}

/** Hz */
export interface VowelLimits {
  f1Minimum: number;
  f1Maximum: number;
  f2Minimum: number;
  f2Maximum: number;
}

/** The sound of a vowel: Praat's VowelEditor. */
export interface VowelSoundSettings {
  sampleRate: number;
  /** Hz at the start. */
  pitch: number;
  /** Octaves per second. */
  pitchSlope: number;
  pitchMinimum: number;
  pitchMaximum: number;
  /** Bandwidths of F1 and F2 are the frequency divided by these. */
  q1: number;
  q2: number;
  /** F3 and higher. */
  higher: { frequency: number; bandwidth: number }[];
}

/**
 * Praat's "Track": in every frame, chooses the formants that together stay close to the reference frequencies, are
 * narrow, and change little from frame to frame. What is drawn and measured is then the result of this. Praat refuses
 * recordings in which a frame has fewer formants than there are tracks, for instance because of digital silence.
 */
export interface FormantTracking {
  /** 1 to 5. */
  tracks: number;
  /** Hz; always five, of which the first `tracks` are used. */
  references: number[];
  /** Per kHz from the reference. */
  frequencyCost: number;
  /** Times bandwidth / frequency. */
  bandwidthCost: number;
  /** Per octave from the previous frame. */
  transitionCost: number;
}

export interface IntensitySettings {
  floor: number;
  /** null = automatic. */
  timeStep: number | null;
  subtractMean: boolean;
}

export interface HarmonicitySettings {
  crossCorrelation: boolean;
  timeStep: number;
  floor: number;
  silenceThreshold: number;
  periodsPerWindow: number;
}

export type WindowShape = "square" | "hamming" | "bartlett" | "welch" | "hanning" | "gaussian";

export interface SpectrogramSettings {
  /** The effective length: the Gaussian window itself is twice as long, the others are not. */
  windowLength: number;
  maxFrequency: number;
  timeStep: number;
  frequencyStep: number;
  windowShape: WindowShape;
}

export type TrendLine = "straight" | "exponentialDecay";

/** Praat: "Robust", "Least squares", "Robust slow" (its standard) and "Robust (Siegel)". */
export type TrendFit = "robust" | "leastSquares" | "robustSlow" | "robustSiegel";
export type PeakInterpolation = "none" | "parabolic" | "cubic" | "sinc70" | "sinc700";

export interface CppsSettings {
  floor: number;
  timeStep: number;
  maxFrequency: number;
  preEmphasisFrom: number;
  subtractTrendBeforeSmoothing: boolean;
  timeAveraging: number;
  quefrencyAveraging: number;
  peakFloor: number;
  peakCeiling: number;
  tolerance: number;
  trendFrom: number;
  trendTo: number;
  trend: TrendLine;
  fit: TrendFit;
  interpolation: PeakInterpolation;
}

/** Voice quality has its own pitch analysis: raw cross-correlation with this floor and ceiling and these thresholds. */
export interface VoiceSettings {
  floor: number;
  ceiling: number;
  maxPeriodFactor: number;
  maxAmplitudeFactor: number;
  silenceThreshold: number;
  voicingThreshold: number;
}

interface OtherSettings {
  formant: FormantSettings;
  intensity: IntensitySettings;
  harmonicity: HarmonicitySettings;
  spectrogram: SpectrogramSettings;
  cpps: CppsSettings;
  voice: VoiceSettings;
}

/** Praat's standard settings; pitch has one set for each method. */
export interface DefaultSettings extends OtherSettings {
  /** For FormantSettings.automaticCeiling when a person switches it on. */
  automaticCeiling: AutomaticCeiling;
  lpc: LpcSettings;
  vowelSound: VowelSoundSettings;
  /** The part of the plane for new places, as in Praat. */
  vowelLimits: VowelLimits;
  pitch: Record<PitchMethod, PitchSettings>;
  /** For when tracking is turned on; `formant.tracking` itself is null. */
  tracking: FormantTracking;
  /** Bandwidth for `ltas`, Hz. */
  ltasBandwidth: number;
}

/** The settings in use: one pitch method. */
export interface Settings extends OtherSettings {
  pitch: PitchSettings;
}

// ---- Results ----

export interface RecordingInfo {
  id: number;
  sampleRate: number;
  channels: number;
  duration: number;
}

export interface SpectrogramData {
  time: Axis;
  frequency: Axis;
  /** dB/Hz re 20 µPa without pre-emphasis, db[frame * frequency.nx + bin]. Always finite; digital silence is very low. */
  db: Float32Array;
}

export interface PitchData {
  axis: Axis;
  /** NaN = voiceless. */
  hz: Float64Array;
  strength: Float64Array;
}

export interface FormantData {
  axis: Axis;
  /** The ceiling that was chosen in each frame; null if it is fixed. */
  ceiling: Float64Array | null;
  /** Slots per frame: formant n (from 1) of frame i is at i * perFrame + n - 1. */
  perFrame: number;
  /** NaN = absent. */
  hz: Float64Array;
  bandwidth: Float64Array;
  /** One value per frame: the maximum squared amplitude in the frame. A power, not dB. */
  intensity: Float64Array;
}

export interface IntensityData {
  axis: Axis;
  db: Float64Array;
}

export interface SpectralMoments {
  centreOfGravity: number;
  standardDeviation: number;
  skewness: number;
  kurtosis: number;
}

export interface SpectrumData {
  /** Frequency. */
  axis: Axis;
  /** dB/Hz re 20 µPa. */
  db: Float64Array;
  moments: SpectralMoments | null;
}

/** Long-term average spectrum. */
export interface LtasData {
  /** Frequency; the values are for bands around these centres. */
  axis: Axis;
  /** dB/Hz re 20 µPa. */
  db: Float64Array;
}

/** At a cursor only `mean` is given: the interpolated value at that time. */
export interface PitchStatistics {
  mean: number | null;
  median: number | null;
  standardDeviation: number | null;
  minimum: number | null;
  maximum: number | null;
}

export interface FormantMeasurement {
  /** Mean over the range, or the value at the cursor. */
  frequency: number | null;
  /** Median over the range (as Praat's "Get quantile of bandwidth"), or the value at the cursor. */
  bandwidth: number | null;
  /** Of the frequency; null at a cursor, as all that follow. */
  median: number | null;
  standardDeviation: number | null;
  /** Between frames by a parabola, as Praat does. */
  minimum: number | null;
  timeOfMinimum: number | null;
  maximum: number | null;
  timeOfMaximum: number | null;
  /** Hz/s from the start to the end of the range, of a parabola through its frames: Praat's "List formant slope". */
  slope: number | null;
}

export interface IntensityMeasurement {
  /** Energy mean over the range, or the value at the cursor. */
  mean: number | null;
  minimum: number | null;
  maximum: number | null;
}

/** Fractions run from 0 to 1; they are not percentages. */
export interface VoiceReport {
  medianPitch: number | null;
  meanPitch: number | null;
  sdPitch: number | null;
  minPitch: number | null;
  maxPitch: number | null;
  pulses: number;
  periods: number;
  meanPeriod: number | null;
  sdPeriod: number | null;
  unvoicedFraction: number | null;
  voiceBreaks: number;
  voiceBreakFraction: number | null;
  jitterLocal: number | null;
  jitterLocalAbsolute: number | null;
  jitterRap: number | null;
  jitterPpq5: number | null;
  jitterDdp: number | null;
  shimmerLocal: number | null;
  shimmerLocalDb: number | null;
  shimmerApq3: number | null;
  shimmerApq5: number | null;
  shimmerApq11: number | null;
  shimmerDda: number | null;
  meanAutocorrelation: number | null;
  meanNhr: number | null;
  meanHnrDb: number | null;
  h1MinusH2Points: number | null;
  h1MinusH2Curve: number | null;
}

export type MeasuredQuantity = "pitch" | "formants" | "intensity" | "harmonicity" | "voice" | "cpps";

export interface Measurements {
  /** The measured range, clipped to the recording; equal at a cursor. */
  from: number;
  to: number;
  pitch: Record<PitchUnit, PitchStatistics>;
  /** Always five: F1 to F5. */
  formants: FormantMeasurement[];
  /** Fewest and most formants in a frame of the range; null at a cursor. */
  formantCount: { minimum: number; maximum: number } | null;
  intensity: IntensityMeasurement;
  /** Mean harmonics-to-noise ratio in dB, or the value at the cursor. */
  harmonicity: number | null;
  /** null at a cursor. */
  voice: VoiceReport | null;
  /** Smoothed cepstral peak prominence in dB; null at a cursor. */
  cpps: number | null;
  /** Why an analysis gave nothing, as a sentence for the user (e.g. the recording is too short). */
  problems: Partial<Record<MeasuredQuantity, string>>;
  /** Still being computed and null for now. Only in the early result that `measure` can give. */
  pending: MeasuredQuantity[];
}

// ---- Vowels and formants, docs/VOWELS.md ----

/** For a range. All lists are in order of ceiling. */
export interface CeilingCandidates {
  ceilings: number[];
  /** Misfit of smooth curves through the formants in the range; null where it cannot be computed. */
  stresses: (number | null)[];
  /** Index of the lowest stress, the best ceiling for this range. */
  best: number | null;
  /** Index of the ceiling that the path has in the middle of the range. */
  current: number;
}

/** Linear prediction in the frame nearest to a time. */
export interface VocalTract {
  /** Of the frame. */
  time: number;
  /** dB/Hz, to be drawn over the spectrum. */
  spectrum: { axis: Axis; db: Float64Array };
  /** Resonances with bandwidths. */
  formants: { frequency: number; bandwidth: number }[];
  /** Areas in m² of equally long tubes; x in m from the glottis to the lips. */
  tract: { axis: Axis; area: Float64Array };
}

/** Frequencies and bandwidths over time. Between points they are interpolated linearly. */
export interface FormantGrid {
  xmin: number;
  xmax: number;
  /** F1, F2, ... */
  formants: { frequency: TierPoint[]; bandwidth: TierPoint[] }[];
}

/** Hz; null where the formant was not found. */
export interface MovedFormant {
  before: number | null;
  asked: number | null;
  measured: number | null;
}

/** One place of a glide through the vowel plane; a single one is a steady vowel. */
export interface VowelPlace {
  /** Seconds from the start. */
  time: number;
  f1: number;
  f2: number;
}

/** What Praat's VowelEditor does with a trajectory. `shift` is in semitones; `extend` goes on to another place. */
export type VowelPathChange =
  | "reverse"
  | { shift: { f1: number; f2: number } }
  | { extend: { f1: number; f2: number; seconds: number } }
  | { duration: number };

/** Where in an interval a vowel is measured: median over the middle half, or the value at the middle. */
export type VowelPart = "middleHalf" | "middle";

/** Hz; null where the analysis has no such formant. */
export interface VowelMeasurement {
  start: number;
  end: number;
  duration: number;
  /** F1 to F4. */
  formants: (number | null)[];
}

/** Praat's formulas. The logarithm is to base 10. */
export type FrequencyScale = "hertz" | "bark" | "mel" | "erb" | "logarithmic";

/** Size of an ellipse: a number of standard deviations, or the share of a normal distribution that it holds. */
export type EllipseSize = { sigmas: number } | { confidence: number };

/** A mark in the plane, in Hz. */
export interface VowelMark {
  label: string;
  f1: number;
  f2: number;
}

/** One vowel of `summariseVowels`. x is F2 and y is F1, in the chosen scale. */
export interface VowelGroup {
  label: string;
  count: number;
  /** In Hz: the mean in the chosen scale, converted back. */
  f1: number;
  f2: number;
  mean: { x: number; y: number };
  /** With fewer than 2 marks null. */
  covariance: { xx: number; xy: number; yy: number } | null;
  /** Outline, x and y alternating, closed; null if Praat would draw none. */
  ellipse: Float64Array | null;
}

export interface TierPoint {
  time: number;
  value: number;
}

export interface Interval {
  start: number;
  end: number;
  text: string;
}

export interface Point {
  time: number;
  text: string;
}

/** Intervals cover the whole time range without gaps. */
export interface IntervalTier {
  type: "intervals";
  name: string;
  intervals: Interval[];
}

export interface PointTier {
  type: "points";
  name: string;
  points: Point[];
}

export type AnnotationTier = IntervalTier | PointTier;

export interface TextGrid {
  xmin: number;
  xmax: number;
  tiers: AnnotationTier[];
}

// ---- Engine ----

/**
 * Create one with `createEngine()` from "./client". Every call runs in a worker.
 *
 * Failures reject with an Error whose message can be shown to the user.
 *
 * Methods that take a `view` drop outdated work: a call that is still waiting is rejected with
 * SupersededError when a newer call of the same method, recording and view arrives. Callers
 * whose requests are independent (an overview strip beside the main waveform, two channels,
 * several intervals at once) must pass different views. Default: "main".
 */
export interface Engine {
  defaults(): Promise<DefaultSettings>;
  /** WAV, AIFF, FLAC, MP3, OGG or M4A. The buffer is transferred and unusable afterwards. */
  open(bytes: ArrayBuffer): Promise<RecordingInfo>;
  /** From the microphone; samples from -1 to 1. */
  openSamples(channels: Float32Array[], sampleRate: number): Promise<RecordingInfo>;
  close(id: number): Promise<void>;
  /** Minimum and maximum for each column, alternating. */
  peaks(id: number, channel: number, from: number, to: number, columns: number, view?: string): Promise<Float32Array>;
  /** One array per channel, for playback. */
  samples(id: number, from: number, to: number): Promise<Float32Array[]>;
  /**
   * The frames of the whole-recording analysis whose centres lie in [from, to): adjacent ranges
   * join without a gap or a repeated frame. Outside `time.xmin`..`time.xmax` there is nothing to draw.
   */
  spectrogram(id: number, settings: SpectrogramSettings, from: number, to: number, view?: string): Promise<SpectrogramData>;
  pitch(id: number, settings: PitchSettings, view?: string): Promise<PitchData>;
  formants(id: number, settings: FormantSettings, view?: string): Promise<FormantData>;
  intensity(id: number, settings: IntensitySettings, view?: string): Promise<IntensityData>;
  spectrum(id: number, from: number, to: number, view?: string): Promise<SpectrumData>;
  /** Of a range, as Praat's "To Ltas" after "Extract part"; `bandwidth` in Hz. */
  ltas(id: number, bandwidth: number, from: number, to: number, view?: string): Promise<LtasData>;
  /**
   * Everything in the measurements panel. from == to: values at the cursor.
   *
   * Voice quality, harmonicity and CPPS take long for a long range. `early` receives what is known so far, with the
   * missing quantities in `pending`: at once, and again when there is more; the last result comes
   * from the promise. Drawing never waits for them. A call that has reached that stage is also
   * dropped if a newer one of the same view arrives.
   */
  measure(
    id: number,
    settings: Settings,
    from: number,
    to: number,
    view?: string,
    early?: (m: Measurements) => void,
  ): Promise<Measurements>;
  // Editing pitch and duration works as Praat's Manipulation, by raw autocorrelation of the mono sound:
  // settings of another method are replaced by defaults().pitch.rawAc.

  /** A new recording; close it when it is no longer needed. An empty duration tier leaves the duration unchanged. */
  resynthesise(id: number, settings: PitchSettings, pitch: TierPoint[], duration: TierPoint[], view?: string): Promise<RecordingInfo>;
  /** Pitch points in Hz; `stylise` is a resolution in semitones, null = all points. */
  pitchPoints(id: number, settings: PitchSettings, stylise: number | null, view?: string): Promise<TierPoint[]>;
  /** Fewer points for the same melody: stylises points that may have been edited, unlike `pitchPoints`. Independent of any recording. */
  simplifyPoints(points: TierPoint[], semitones: number): Promise<TierPoint[]>;
  /** 16-bit WAV; `clipped` is the number of samples that did not fit. */
  encodeWav(id: number, from: number, to: number): Promise<{ bytes: Uint8Array; clipped: number }>;

  // ---- Vowels and formants, docs/VOWELS.md ----

  /** How well each ceiling fits a range; `from = to` means the whole recording. With `automaticCeiling` null, the standard ones around the fixed ceiling, which is then `current`. */
  ceilings(id: number, settings: FormantSettings, from: number, to: number, view?: string): Promise<CeilingCandidates>;
  /** What linear prediction says about the frame nearest to `time`: for a selection, its middle. */
  vocalTract(id: number, settings: LpcSettings, time: number, view?: string): Promise<VocalTract>;
  /** The sound without its formants, by inverse filtering: a new recording; close it when it is no longer needed. */
  voiceSource(id: number, settings: LpcSettings, view?: string): Promise<RecordingInfo>;
  /** F1 to F5 of the analysis as a grid that can be edited. */
  formantGrid(id: number, settings: FormantSettings, view?: string): Promise<FormantGrid>;
  /**
   * The grid with a formant (0 = F1) moved between two times: "raise F1 by 100 Hz here". The change grows and fades
   * over 25 ms inside the stretch, because a sudden one is heard as a jump of the level.
   */
  shiftFormant(
    grid: FormantGrid,
    formant: number,
    shift: { hertz: number } | { factor: number },
    from: number,
    to: number,
  ): Promise<FormantGrid>;
  /**
   * A new recording: this one with its formants moved from one grid, that of `formantGrid`, to an edited one. It is
   * computed on the recording itself, at its own rate and in all channels: before the first changed point, and after
   * the last one when the resonances have died out, every sample stays, and so does all sound above the formants.
   * The level may rise above 1, so `encodeWav` may clip. Praat has only a chain of steps that changes the whole sound.
   */
  changeFormants(id: number, before: FormantGrid, after: FormantGrid, view?: string): Promise<RecordingInfo>;
  /**
   * What became of F1 to F3 in a stretch, to say "asked 600, measured 596 Hz": medians in `id`, in the grid `after`, and
   * in `changed`, the result of `changeFormants`. The analysis of `changed` is the one that `formants` draws.
   */
  movedFormants(
    id: number,
    changed: number,
    after: FormantGrid,
    settings: FormantSettings,
    from: number,
    to: number,
    view?: string,
  ): Promise<MovedFormant[]>;

  /** One result for each interval, in order. */
  vowels(
    id: number,
    settings: FormantSettings,
    intervals: { start: number; end: number }[],
    part: VowelPart,
    view?: string,
  ): Promise<VowelMeasurement[]>;
  /** Means and ellipses for each label, in alphabetical order, as Praat's scatter plot with ellipses. */
  summariseVowels(marks: VowelMark[], scale: FrequencyScale, size: EllipseSize): Promise<VowelGroup[]>;
  /** Hz to a scale, for axes and marks. */
  toScale(hertz: Float64Array, scale: FrequencyScale): Promise<Float64Array>;
  fromScale(values: Float64Array, scale: FrequencyScale): Promise<Float64Array>;

  /** To play at once: it never waits for an analysis. The last place gives the duration; a single one has `duration`. */
  vowelSound(settings: VowelSoundSettings, path: VowelPlace[], duration: number): Promise<{ samples: Float32Array; sampleRate: number }>;
  /** The same as a new recording, to save or analyse. */
  vowelRecording(settings: VowelSoundSettings, path: VowelPlace[], duration: number): Promise<RecordingInfo>;

  changeVowelPath(path: VowelPlace[], change: VowelPathChange): Promise<VowelPlace[]>;

  parseTextGrid(bytes: ArrayBuffer): Promise<TextGrid>;
  writeTextGrid(grid: TextGrid): Promise<string>;
}

/** The result is no longer wanted: ignore it, a newer request is on its way. */
export class SupersededError extends Error {
  override name = "SupersededError";
  constructor() {
    super("Replaced by a newer request.");
  }
}
