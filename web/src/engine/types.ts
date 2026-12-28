// The contract between the app and the analysis engine (docs/SPEC.md).
// Settings and results mirror the Rust structs in crates/parla-core, in camelCase.
// Times are in seconds, frequencies in Hz. A value that is undefined is null, or NaN in a typed array.

/** Evenly spaced samples or frames; sample i lies at x1 + i * dx. */
import type { AlignedText, AlignOptions } from "./align";
import type { MfaAlignedText, MfaOptions } from "./mfa";
import type { TranscribeOptions, Transcript } from "./transcribe";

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
  /** The method of Audapter in place of all this; of the other settings, only the ceiling counts, as the kind of speaker. */
  audapter: AudapterSettings | null;
}

/** The formant tracker of Audapter, a program that changes a voice while the person speaks. */
export interface AudapterSettings {
  /** null = 13 for a man and 11 for others. */
  order: number | null;
  /** The harmonics are smoothed away before linear prediction. */
  liftering: boolean;
  /** How earlier snapshots take part in the choice. Only "average" is Audapter's. */
  past: "average" | "viterbi" | "nothing";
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

// ---- Pauses and more measurements, docs/HANDWORK.md ----

/** Praat's "To TextGrid (silences)". */
export interface SilenceSettings {
  /** Lowest pitch, Hz; determines the window of the intensity. */
  pitchFloor: number;
  /** null = automatic. */
  timeStep: number | null;
  /** dB; negative: how far below the loudest moment a silence begins. */
  threshold: number;
  shortestSilence: number;
  shortestSounding: number;
  silentLabel: string;
  soundingLabel: string;
  /** Listen to 80 to 8000 Hz only, as Praat's command for a Sound does. */
  bandFilter: boolean;
}

/** Praat's "To TextGrid (speech activity, LTSF)", for recordings with noise. */
export interface SpeechActivitySettings {
  /** null = automatic. */
  timeStep: number | null;
  longTermWindow: number;
  shortTermWindow: number;
  minFrequency: number;
  maxFrequency: number;
  /** Speech is where the spectrum is less flat than this. */
  flatnessThreshold: number;
  /** dB below the loudest moment; what is softer is no speech either. At -50 or lower it does not count. */
  silenceThreshold: number;
  shortestNonSpeech: number;
  shortestSpeech: number;
  nonSpeechLabel: string;
  speechLabel: string;
}

/** Hz */
export interface Band {
  from: number;
  to: number;
}

export type LtasAveraging = "energy" | "sones" | "db";
export type LineFit = "leastSquares" | "robust";

/** A line through a long-term average spectrum: "Report spectral trend" (earlier "tilt"). */
export interface TrendSettings {
  band: Band;
  /** Straight over the logarithm of the frequency. */
  logarithmic: boolean;
  fit: LineFit;
}

/** "To Ltas (pitch-corrected)": from single periods of the voice, so that harmonics do not show. */
export interface VoicedLtasSettings {
  pitchFloor: number;
  pitchCeiling: number;
  maxFrequency: number;
  bandwidth: number;
  shortestPeriod: number;
  longestPeriod: number;
  maxPeriodFactor: number;
  /** For `harmonicLtas`: how many values, counting the one for 0 Hz as Praat does. */
  harmonics: number;
}

export interface LtasMeasureSettings {
  /** Of the pitch-corrected one (`MoreSettings.voicedLtas`); otherwise of everything, with `bandwidth`. */
  voiced: boolean;
  bandwidth: number;
  averaging: LtasAveraging;
  /** For `slope`: the level of `high` minus that of `low`. */
  low: Band;
  high: Band;
  /** For `peakHeight`: the level of `peak` above what lies beside it in `environment`. */
  environment: Band;
  peak: Band;
  trend: TrendSettings;
}

/** Glottal-to-noise excitation ratio, Hz. */
export interface GneSettings {
  minFrequency: number;
  maxFrequency: number;
  bandwidth: number;
  step: number;
}

/** For `measureMore`. */
export interface MoreSettings {
  /** `band` for energy and density, `low` and `high` for the differences. */
  spectrum: { band: Band; low: Band; high: Band };
  ltas: LtasMeasureSettings;
  voicedLtas: VoicedLtasSettings;
  gne: GneSettings;
}

/** Filters of a bark or mel spectrogram, in bark or mel. */
export interface FilterBankSettings {
  windowLength: number;
  timeStep: number;
  /** Centre of the first filter. */
  first: number;
  /** Between the centres. */
  spacing: number;
  /** null = as high as the recording goes. */
  highest: number | null;
}

export interface CochleagramSettings {
  timeStep: number;
  /** Width of a band in bark. */
  resolution: number;
  windowLength: number;
  /** Seconds in which the ear recovers from a sound. */
  forwardMasking: number;
}

/** Filters in mel. */
export interface MfccSettings extends FilterBankSettings {
  coefficients: number;
}

/** What can be drawn instead of the spectrogram. */
export type AuditorySettings =
  | ({ kind: "bark" | "mel" } & FilterBankSettings)
  | ({ kind: "cochleagram" } & CochleagramSettings);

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
  /** For when it is turned on; `formant.audapter` itself is null. */
  audapter: AudapterSettings;
  /** Bandwidth for `ltas`, Hz. */
  ltasBandwidth: number;
  silences: SilenceSettings;
  speechActivity: SpeechActivitySettings;
  more: MoreSettings;
  /** For `trendLine`: Praat's "Compute trend line". */
  trendLine: TrendSettings;
  auditory: { bark: AuditorySettings; mel: AuditorySettings; cochleagram: AuditorySettings };
  mfcc: MfccSettings;
  edit: EditDefaults;
}

/** The settings in use: one pitch method. */
export interface Settings extends OtherSettings {
  pitch: PitchSettings;
}

/**
 * For `measure`: the settings with a person's corrections, which belong to one document and not to the preferences.
 * Leave them out, or null, for the analysis as it is.
 */
export interface MeasureSettings extends Settings {
  /** For everything that `measure` gives as `pitch`. */
  pitchEdits?: PitchEdits | null;
  /** For jitter, shimmer and all else in the voice report that depends on pulses. */
  pulseEdits?: PulseEdits | null;
}

// ---- Corrections by hand, docs/HANDWORK.md ----
// Plain data for the document. They belong to the analysis of one recording with certain settings. If the settings or the
// sound have changed, `fitPitchEdits` and `fitPulseEdits` make them fit the new analysis, as far as possible; everything
// else rejects edits that do not fit exactly.

/** What a person chose in one frame of the pitch analysis. */
export interface PitchCorrection {
  /** The time that the frame stands for: half a time step on each side of its centre. Both move with a change of the sound. */
  from: number;
  to: number;
  /** Of the candidate, in Hz; 0 = voiceless. */
  frequency: number;
}

/** Changes of the whole contour, as Praat's commands of these names: they give frequencies that are no candidates. */
export type PitchStep =
  | { kind: "killOctaveJumps" }
  /** Also gives voiceless stretches between voiced ones a pitch. */
  | { kind: "interpolate" }
  /** `bandwidth` in Hz; Praat's standard is 10. Less is smoother. */
  | { kind: "smooth"; bandwidth: number };

export interface PitchEdits {
  /** One for each corrected frame, in order of time. Their number is the number of corrected frames. */
  corrections: PitchCorrection[];
  /** Made after the corrections, in this order. */
  steps: PitchStep[];
}

export interface EditedPitch extends PitchData {
  /** For each frame: 0 = as measured, 1 = chosen by a person, 2 = changed by a step. */
  edited: Uint8Array;
}

/** All candidates of some frames, for drawing and for `changePitch`. */
export interface PitchCandidates {
  /** Of these frames; frame i here is frame `first + i` of the analysis. */
  axis: Axis;
  first: number;
  /** The candidates of frame i are at starts[i] up to starts[i + 1] in the lists below. */
  starts: Uint32Array;
  /** 0 = the voiceless candidate, which every frame has. The order is that of the analysis, whatever was corrected. */
  hz: Float32Array;
  /** Mostly from 0 to 1; the voiceless one has 0. */
  strength: Float32Array;
  /** For each frame, which candidate (from 0) is chosen now, with the corrections and without the steps. */
  chosen: Uint16Array;
}

/** `candidate` is its place among those of its frame in `PitchCandidates`. */
export type PitchChange =
  | { choose: { frame: number; candidate: number } }
  | {
      /**
       * Up and down as in Praat: to the candidate nearest to 2, 1/2, 3/2 or 2/3 times the frequency, within 10 %; where
       * there is none, the frame stays. `voice` gives voiceless frames their best voiced candidate; voiced ones stay.
       * `measured` takes the corrections back.
       */
      move: "octaveUp" | "octaveDown" | "fifthUp" | "fifthDown" | "unvoice" | "voice" | "measured";
      from: number;
      to: number;
    };

export interface ChangedPitch {
  edits: PitchEdits;
  /** Frames that have another frequency now. */
  changed: number;
  /** Frames in the range that the move was for, but that have no candidate there: "3 frames have none an octave higher". */
  without: number;
}

/** Pulses that a person changed: what counts are the measured ones without `removed` and with `added`. Seconds, ascending. */
export interface PulseEdits {
  removed: number[];
  added: number[];
}

/** Pulses of the voice analysis in a range, with the edits. */
export interface PulseData {
  times: Float64Array;
  /** For each: 0 = measured, 1 = added by a person. */
  added: Uint8Array;
  /** Measured ones that a person removed, to be drawn as such. */
  removed: Float64Array;
}

export type PulseChange =
  | { add: number }
  /** The nearest one. */
  | { removeNear: number }
  | { remove: { from: number; to: number } }
  /** Takes the changes back. */
  | { measured: { from: number; to: number } };

export interface ChangedPulses {
  edits: PulseEdits;
  changed: number;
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

/** Intervals for a new tier; they cover the whole recording. */
export interface Pauses {
  intervals: Interval[];
  /**
   * dB between the loudest and the softest moment; null if it was not needed. Below 10 dB Praat warns: the
   * recording may have no pauses, or too much noise.
   */
  loudnessRange: number | null;
}

export type MoreQuantity = "spectrum" | "ltas" | "gne";

/** null where it is undefined, and for a quantity that was not asked for or that failed. */
export interface MoreMeasurements {
  from: number;
  to: number;
  spectrum: {
    /** Pa² s */
    bandEnergy: number | null;
    /** Pa²/Hz² */
    bandDensity: number | null;
    /** dB, high band minus low band. */
    energyDifference: number | null;
    densityDifference: number | null;
  } | null;
  ltas: {
    /** dB, high band minus low band. */
    slope: number | null;
    /** dB */
    peakHeight: number | null;
    /** Level at a frequency f in Hz: offset + slope * f, or offset + slope * log10(f). dB, and dB/Hz or dB/decade. */
    trend: { slope: number; offset: number } | null;
  } | null;
  /** 0 to 1; the higher, the more the voice is excited by pulses and not by noise. */
  gne: number | null;
  /** Why a quantity is missing, as a sentence for the user. */
  problems: Partial<Record<MoreQuantity, string>>;
}

/** A spectrogram in the bands of hearing. */
export interface AuditoryData {
  time: Axis;
  /** In bark or mel. */
  bands: Axis;
  scale: "bark" | "mel";
  /** Centre of each band in Hz, by the formula that Praat uses for this kind. */
  hertz: Float64Array;
  /** dB for "bark" and "mel", phon for "cochleagram". */
  unit: "dB" | "phon";
  /** values[frame * bands.nx + band]. Always finite; silence is very low. */
  values: Float32Array;
  /** Highest value in the whole recording, for the darkest colour. */
  maximum: number;
}

/** Mel-frequency cepstral coefficients. */
export interface MfccData {
  axis: Axis;
  /** Per frame, without the energy. Fewer than asked for if there are not more filters. */
  coefficients: number;
  /** values[frame * (coefficients + 1) + k]; k = 0 is the energy, which Praat calls c0. */
  values: Float64Array;
}

/** At a cursor only `mean` is given: the interpolated value at that time. */
export interface PitchStatistics {
  mean: number | null;
  median: number | null;
  standardDeviation: number | null;
  minimum: number | null;
  maximum: number | null;
  /** Of the unit per second, over the voiced frames; Praat's "Get mean absolute slope". */
  meanAbsoluteSlope: number | null;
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
  /** Semitones per second; null at a cursor. */
  pitchSlopeWithoutOctaveJumps: number | null;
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

// ---- Editing the sound, docs/HANDWORK.md, section 3 ----

/**
 * One step, as plain data. The document keeps the opened recording and a list of steps; `Engine.edit` makes the result.
 * Times are in seconds, in the sound as it is before the step. A step on a stretch concerns the samples in
 * [from, to]; to change everything, use 0 and the duration.
 */
export type EditStep =
  | { kind: "cut"; from: number; to: number }
  /** Cuts everything else. */
  | { kind: "keep"; from: number; to: number }
  /** In place of [from, to]; with `from = to`, at the cursor. Praat's paste before and after a selection: at its start or end. */
  | { kind: "paste"; from: number; to: number; source: string }
  | { kind: "insertSilence"; at: number; duration: number }
  | { kind: "silence"; from: number; to: number }
  | { kind: "reverse"; from: number; to: number }
  /** From silence at `from` to the full level at `to`. */
  | { kind: "fadeIn"; from: number; to: number }
  | { kind: "fadeOut"; from: number; to: number }
  | { kind: "level"; from: number; to: number; dB: number }
  | { kind: "multiply"; from: number; to: number; factor: number }
  | { kind: "filter"; from: number; to: number; filter: SoundFilter; scale: FilterScale }
  /** Praat's "Reduce noise" of the whole recording, of which [from, to] is taken. */
  | { kind: "reduceNoise"; from: number; to: number; settings: NoiseSettings }
  /** The largest absolute value in any channel becomes `peak`; 1 is full scale. */
  | { kind: "scalePeak"; peak: number }
  | { kind: "scaleIntensity"; dB: number }
  | { kind: "subtractMean" }
  | { kind: "resample"; sampleRate: number; precision: number }
  /** By overlap-add, `factor` from more than 0 to 3; only mono, as in Praat. */
  | { kind: "lengthen"; factor: number; floor: number; ceiling: number }
  /** Joins another sound to the start or the end; in `overlap` seconds one fades into the other. */
  | { kind: "append"; at: "start" | "end"; source: string; overlap: number }
  /** From 0. */
  | { kind: "extractChannel"; channel: number }
  /** The mean of the channels. */
  | { kind: "mono" }
  /** The channels of another sound beside those that are there: two mono files become stereo. */
  | { kind: "addChannels"; source: string }
  /** What `resynthesise` does: new pitch and durations. The result is mono. */
  | { kind: "manipulation"; settings: PitchSettings; edits: PitchEdits | null; pitch: TierPoint[]; duration: TierPoint[] }
  /**
   * What `changeFormants` does: the frequencies of F1, F2, ..., in place of those that the analysis finds in the sound at this
   * step; null = as it finds them.
   */
  | { kind: "formants"; settings: FormantSettings; lines: (TierPoint[] | null)[] };

/** What `paste`, `append` and `addChannels` take, by the names that the steps use. The document keeps this table too. */
export type EditSources = Record<string, EditSource>;

/**
 * Either an open recording: another file, whose number the document looks up before the call.
 * Or a copied stretch: what the opened recording, or an open one that is given, was after `steps`, from `from` to `to`.
 * Copying stores only this.
 *
 * Sampling frequencies and numbers of channels must be equal; with `convert`, the source is resampled and gets
 * the channels of the recording (mono twice, or the mean).
 */
export type EditSource = ({ recording: number } | { recording?: number; steps: EditStep[]; from: number; to: number }) & { convert?: boolean };

export type SoundFilter =
  /** Hz. `to: 0` = up to the highest frequency. */
  | { kind: "passBand"; from: number; to: number; smoothing: number }
  | { kind: "stopBand"; from: number; to: number; smoothing: number }
  | { kind: "oneFormant"; frequency: number; bandwidth: number }
  | { kind: "preEmphasis"; from: number }
  | { kind: "deEmphasis"; from: number };

/**
 * What happens to the level of what was filtered. "peak": its largest value becomes 0.99, as Praat does after
 * `oneFormant`, `preEmphasis` and `deEmphasis`. "intensity": it is as loud as before. "none": as it comes, as Praat does after a band.
 */
export type FilterScale = "none" | "peak" | "intensity";

/** Praat's "Reduce noise": spectral subtraction, after a band filter. */
export interface NoiseSettings {
  /** Where there is only noise. `from = to`: the softest stretch of twice the window length, found for each channel. */
  noise: { from: number; to: number };
  windowLength: number;
  band: { from: number; to: number; smoothing: number };
  /** Below 0: about how much softer the noise gets. 0 only filters the band, as Praat 7.0.04's "Remove noise" does. */
  dB: number;
}

/** What Praat's forms start with. */
export interface EditDefaults {
  passBand: { from: number; to: number; smoothing: number };
  oneFormant: { frequency: number; bandwidth: number };
  emphasisFrom: number;
  noise: NoiseSettings;
  peak: number;
  intensity: number;
  resamplePrecision: number;
  lengthen: { factor: number; floor: number; ceiling: number };
  overlap: number;
}

/**
 * What a step did to time: [from, to) of the sound before it lasts `duration` after it. A cut has 0; an insertion has `from = to`.
 * "new": what was there is gone, "stretched": it is there, longer or shorter. A step has none, one, or (`keep`) two,
 * each in the times after the one before.
 */
export interface TimeChange {
  from: number;
  to: number;
  duration: number;
  content: "new" | "stretched";
}

/** The edited recording. */
export interface EditedRecording extends RecordingInfo {
  /** For each step. */
  changes: TimeChange[][];
}

/** A label that has no place any more. */
export interface LostLabel {
  /** Name of the tier. */
  tier: string;
  text: string;
  start: number;
  /** Of a point the same as `start`. */
  end: number;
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
  /** The contour with a person's edits; `pitch` gives the measured one. */
  editedPitch(id: number, settings: PitchSettings, edits: PitchEdits, view?: string): Promise<EditedPitch>;
  /** Of the frames whose centres lie in [from, to]. Ask for the visible part only. */
  pitchCandidates(
    id: number,
    settings: PitchSettings,
    edits: PitchEdits | null,
    from: number,
    to: number,
    view?: string,
  ): Promise<PitchCandidates>;
  /** The edits after a click or a command; the given ones stay as they are. */
  changePitch(id: number, settings: PitchSettings, edits: PitchEdits | null, change: PitchChange): Promise<ChangedPitch>;
  /**
   * The corrections for another analysis: after a change of settings, or with times that were moved because the sound was
   * changed. Every frame inside a corrected stretch gets the candidate nearest to the corrected frequency, if one is
   * within 5 %; voicelessness always fits. A correction between the frames goes to the nearest one, if that has none.
   * `lost` are those for which no frame had such a candidate.
   */
  fitPitchEdits(
    id: number,
    settings: PitchSettings,
    edits: PitchEdits,
  ): Promise<{ edits: PitchEdits; lost: PitchCorrection[] }>;
  /** The contour with its candidates as a Pitch file, which Praat reads: "Read from file...". */
  writePitch(id: number, settings: PitchSettings, edits: PitchEdits | null): Promise<string>;
  /** The pulses behind the voice report in [from, to]. */
  pulses(
    id: number,
    settings: VoiceSettings,
    edits: PulseEdits | null,
    from: number,
    to: number,
    view?: string,
  ): Promise<PulseData>;
  changePulses(id: number, settings: VoiceSettings, edits: PulseEdits | null, change: PulseChange): Promise<ChangedPulses>;
  /**
   * The edits for another analysis, or with times that were moved. A removed pulse is the nearest measured one within a
   * quarter of the period there; `lost` are those without one. An added pulse goes when the analysis has one itself there.
   */
  fitPulseEdits(id: number, settings: VoiceSettings, edits: PulseEdits): Promise<{ edits: PulseEdits; lost: number[] }>;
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
    settings: MeasureSettings,
    from: number,
    to: number,
    view?: string,
    early?: (m: Measurements) => void,
  ): Promise<Measurements>;
  // Editing pitch and duration works as Praat's Manipulation, by raw autocorrelation of the mono sound:
  // settings of another method are replaced by defaults().pitch.rawAc. With `edits`, the edited contour of the analysis
  // with exactly these settings is used instead, as Praat's "To Manipulation" from a Sound and a Pitch.

  /** A new recording; close it when it is no longer needed. An empty duration tier leaves the duration unchanged. */
  resynthesise(
    id: number,
    settings: PitchSettings,
    pitch: TierPoint[],
    duration: TierPoint[],
    view?: string,
    edits?: PitchEdits | null,
  ): Promise<RecordingInfo>;
  /** Pitch points in Hz; `stylise` is a resolution in semitones, null = all points. */
  pitchPoints(
    id: number,
    settings: PitchSettings,
    stylise: number | null,
    view?: string,
    edits?: PitchEdits | null,
  ): Promise<TierPoint[]>;
  /** Fewer points for the same melody: stylises points that may have been edited, unlike `pitchPoints`. Independent of any recording. */
  simplifyPoints(points: TierPoint[], semitones: number): Promise<TierPoint[]>;
  /** 16-bit WAV; `clipped` is the number of samples that did not fit. */
  encodeWav(id: number, from: number, to: number): Promise<{ bytes: Uint8Array; clipped: number }>;
  /**
   * Words and phones of a given text with their times in `from..to`, as Praat's "Align interval" gives them (docs/WORDS.md). The first
   * time it loads files: `alignDownload` says how many bytes. Of several channels, their mean.
   */
  align(id: number, from: number, to: number, text: string, options?: AlignOptions): Promise<AlignedText>;
  /**
   * The words that a recogniser hears in `from..to` (docs/speech-models.md). The first time it loads files: `transcribeDownload` says
   * how many bytes. Of several channels, their mean. No words if there is no speech.
   */
  transcribe(id: number, from: number, to: number, options?: TranscribeOptions): Promise<Transcript>;
  /** Loads what `transcribe` and `align` need in these languages ahead of time, for instance while somebody is still speaking. */
  prepareWords(heard: string, aligned: string | null): Promise<void>;
  /**
   * As `align`, for English, by the method and the model of the Montreal Forced Aligner (docs/WORDS.md). `to` lies in the recording.
   * The first time it loads files: `mfaDownload` says how many bytes. Rejects with a `NoAlignment` if this method has no answer.
   */
  alignMfa(id: number, from: number, to: number, text: string, options?: MfaOptions): Promise<MfaAlignedText>;
  /** Loads what `alignMfa` needs ahead of time. */
  prepareMfa(): Promise<void>;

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

  // ---- Pauses and more measurements, docs/HANDWORK.md ----

  /** Intervals of silence and sound. With another threshold, durations or labels the answer comes at once. */
  silences(id: number, settings: SilenceSettings, view?: string): Promise<Pauses>;
  /** Intervals of speech and no speech, in noise. */
  speechActivity(id: number, settings: SpeechActivitySettings, view?: string): Promise<Pauses>;

  /** Those in `what` only: "gne" takes long for a long range. */
  measureMore(
    id: number,
    settings: MoreSettings,
    from: number,
    to: number,
    what: MoreQuantity[],
    view?: string,
  ): Promise<MoreMeasurements>;
  /** The peak of the spectrum of a range that is nearest to a frequency; `level` in dB/Hz. null = there is none. */
  nearestPeak(id: number, from: number, to: number, frequency: number, view?: string): Promise<{ frequency: number; level: number } | null>;
  /** Of the periods of the voice in a range, see `VoicedLtasSettings`. */
  voicedLtas(id: number, settings: VoicedLtasSettings, from: number, to: number, view?: string): Promise<LtasData>;
  /** The level of each harmonic, in dB re 20 µPa: `db[1]` is that of the first, `db[0]` that of the constant pressure. */
  harmonicLtas(id: number, settings: VoicedLtasSettings, from: number, to: number, view?: string): Promise<LtasData>;
  /** The trend line to draw over an LTAS: its value in each band. For "of everything" or "voiced", as in `ltas.voiced`. */
  trendLine(id: number, trend: TrendSettings, settings: MoreSettings, from: number, to: number, view?: string): Promise<LtasData>;

  /** As `spectrogram`: adjacent ranges join. */
  auditorySpectrogram(id: number, settings: AuditorySettings, from: number, to: number, view?: string): Promise<AuditoryData>;

  // ---- Editing the sound ----

  /**
   * The opened recording after `steps`, as a recording with a new number. `opened` itself never changes, and an empty list
   * gives a copy of it.
   *
   * There is one result for each opened recording: the earlier one is closed when the new one is ready, and calls that still use it
   * are rejected with SupersededError. So undo is a call with one step less, and redo one with it again. Both, and one step more,
   * are quick: the engine keeps what each step removed, up to 128 MB, and starts from the opened recording if that is not enough.
   * Nothing is analysed until it is asked for. If it fails, the earlier result stays.
   */
  edit(opened: number, steps: EditStep[], sources?: EditSources): Promise<EditedRecording>;
  /** Where the waveform of a channel (from 0) goes through zero, nearest to each time; NaN if it never does. */
  nearestZeroCrossings(id: number, channel: number, times: number[]): Promise<Float64Array>;
  /** One channel (from 0) as a recording of its own, for analysing and measuring that instead of the mean of all. Close it as any other. */
  oneChannel(id: number, channel: number): Promise<RecordingInfo>;
  /**
   * Annotation after the changes of a step, by the rules of Praat's "Extract part" and "Concatenate". One difference: an interval
   * that a cut or an insertion went through stays one interval, where Praat makes two with the same label. `inserted` is the
   * annotation of what was pasted; its tiers go to those of the same name and kind.
   */
  followEdit(grid: TextGrid, changes: TimeChange[], inserted?: TextGrid | null): Promise<{ grid: TextGrid; lost: LostLabel[] }>;
  /** The same for times (a selection, corrections); NaN where the time is gone. */
  followTimes(times: Float64Array, changes: TimeChange[]): Promise<Float64Array>;
  /** Praat's "Extract part" of a TextGrid, with times from 0: beside `encodeWav` of the same range, or for `inserted`. */
  textGridPart(grid: TextGrid, from: number, to: number): Promise<TextGrid>;

  mfcc(id: number, settings: MfccSettings, view?: string): Promise<MfccData>;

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
