// The contract between the app and the analysis engine (docs/SPEC.md).
// Settings and results mirror the Rust structs in crates/praatrs-core, in camelCase.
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

export interface SpectrogramSettings {
  windowLength: number;
  maxFrequency: number;
  timeStep: number;
  frequencyStep: number;
}

export type TrendLine = "straight" | "exponentialDecay";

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
  robustFit: boolean;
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
  pitch: Record<PitchMethod, PitchSettings>;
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
  /** Of the frequency; null at a cursor. */
  median: number | null;
  standardDeviation: number | null;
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
