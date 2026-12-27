// The measurements as columns, for the batch table and for CSV files.
import type { FormantMeasurement, Measurements, MoreMeasurements, PitchStatistics, PitchUnit, VoiceReport } from "../engine/types";
import { UNITS, exact, fixed, percent } from "../format";

export type ColumnGroup = "pitch" | "formants" | "intensity" | "voice" | "spectrum";
export const COLUMN_GROUPS: { id: ColumnGroup; label: string }[] = [
  { id: "pitch", label: "Pitch" },
  { id: "formants", label: "Formants" },
  { id: "intensity", label: "Intensity" },
  { id: "voice", label: "Voice quality" },
  { id: "spectrum", label: "Spectrum bands, GNE" },
];

export interface Column {
  group: ColumnGroup;
  /** In files: lower case with the unit, ready for R or Python. */
  id: string;
  label: string;
  unit: string;
  /** In files only: the table on the screen would become too wide. */
  file?: true;
  value: (m: Measurements, more?: MoreMeasurements | null) => number | null;
  show: (v: number | null) => string;
}

const column = (group: ColumnGroup, id: string, label: string, unit: string, digits: number, value: Column["value"]): Column => ({
  group, id, label, unit, value, show: (v) => fixed(v, digits),
});

const share = (id: string, label: string, key: keyof VoiceReport, digits = 3): Column => ({
  group: "voice", id: `${id}_fraction`, label, unit: "%", value: (m) => m.voice?.[key] ?? null, show: (v) => percent(v, digits),
});
const voice = (id: string, label: string, unit: string, digits: number, key: keyof VoiceReport) =>
  column("voice", id, label, unit, digits, (m) => m.voice?.[key] ?? null);

const formants = (key: keyof FormantMeasurement, numbers: number[], id: (n: number) => string, label: (n: number) => string): Column[] =>
  numbers.map((n) => column("formants", id(n), label(n), "Hz", 0, (m) => m.formants[n - 1]?.[key] ?? null));
const mean = (...numbers: number[]) => formants("frequency", numbers, (n) => `f${n}_mean_hz`, (n) => `F${n} mean`);
const ALL = [1, 2, 3, 4, 5];

/** The means of the first three formants come first: they are what a table of vowels is about. */
const FORMANTS: Column[] = [
  ...mean(1, 2, 3),
  ...mean(4, 5),
  ...formants("median", ALL, (n) => `f${n}_median_hz`, (n) => `F${n} median`),
  ...formants("standardDeviation", ALL, (n) => `f${n}_sd_hz`, (n) => `F${n} SD`),
  ...formants("bandwidth", ALL, (n) => `b${n}_median_hz`, (n) => `B${n}`),
  ...([
    ["minimum", "min_hz"], ["timeOfMinimum", "time_of_min_s"], ["maximum", "max_hz"], ["timeOfMaximum", "time_of_max_s"], ["slope", "slope_hz_per_s"],
  ] as const).flatMap(([key, id]) => formants(key, ALL, (n) => `f${n}_${id}`, (n) => `F${n} ${key}`).map((c) => ({ ...c, file: true as const }))),
];

const further = (id: string, label: string, unit: string, digits: number, value: (m: MoreMeasurements) => number | null | undefined): Column =>
  column("spectrum", id, label, unit, digits, (_, m) => (m && value(m)) ?? null);

/** The bands are those in the panel of Analyze. */
const FURTHER: Column[] = [
  { ...further("band_energy_pa2_s", "Energy of the band", "Pa² s", 0, (m) => m.spectrum?.bandEnergy), show: (v) => (v === null ? "–" : v.toExponential(2)) },
  { ...further("band_density_pa2_per_hz2", "Density in the band", "Pa²/Hz²", 0, (m) => m.spectrum?.bandDensity), show: (v) => (v === null ? "–" : v.toExponential(2)) },
  further("band_energy_difference_db", "High − low, energy", "dB", 2, (m) => m.spectrum?.energyDifference),
  further("band_density_difference_db", "High − low, density", "dB", 2, (m) => m.spectrum?.densityDifference),
  further("ltas_slope_db", "LTAS slope", "dB", 2, (m) => m.ltas?.slope),
  further("ltas_peak_height_db", "LTAS peak height", "dB", 2, (m) => m.ltas?.peakHeight),
  further("ltas_trend_slope", "LTAS trend", "dB/Hz or dB/decade", 5, (m) => m.ltas?.trend?.slope),
  further("ltas_trend_offset_db", "LTAS trend, offset", "dB", 2, (m) => m.ltas?.trend?.offset),
  further("gne", "GNE", "", 3, (m) => m.gne),
];

const UNIT_IDS: Record<PitchUnit, string> = { hertz: "hz", semitones: "st", mel: "mel", erb: "erb" };

function pitch(unit: PitchUnit): Column[] {
  const { short, digits } = UNITS.find((u) => u.id === unit)!;
  const one = (id: string, label: string, key: keyof PitchStatistics) =>
    column("pitch", `pitch_${id}_${UNIT_IDS[unit]}`, label, short, digits, (m) => m.pitch[unit][key]);
  return [
    one("mean", "Mean pitch", "mean"),
    one("median", "Median pitch", "median"),
    one("sd", "Pitch SD", "standardDeviation"),
    one("min", "Minimum pitch", "minimum"),
    one("max", "Maximum pitch", "maximum"),
    { ...one("slope", "Mean absolute slope", "meanAbsoluteSlope"), id: `pitch_slope_${UNIT_IDS[unit]}_per_s`, file: true },
    { ...column("pitch", "pitch_slope_without_octave_jumps_st_per_s", "Slope without octave jumps", "st/s", 2, (m) => m.pitchSlopeWithoutOctaveJumps), file: true },
  ];
}

const OTHERS: Column[] = [
  column("intensity", "intensity_mean_db", "Mean intensity", "dB", 2, (m) => m.intensity.mean),
  column("intensity", "intensity_min_db", "Minimum intensity", "dB", 2, (m) => m.intensity.minimum),
  column("intensity", "intensity_max_db", "Maximum intensity", "dB", 2, (m) => m.intensity.maximum),
  voice("hnr_voiced_db", "HNR, voiced parts", "dB", 2, "meanHnrDb"),
  share("jitter_local", "Jitter (local)", "jitterLocal"),
  { ...voice("jitter_local_absolute_s", "Jitter (local, absolute)", "µs", 1, "jitterLocalAbsolute"), show: (v) => fixed(v === null ? null : v * 1e6, 1) },
  share("jitter_rap", "Jitter (rap)", "jitterRap"),
  share("jitter_ppq5", "Jitter (ppq5)", "jitterPpq5"),
  share("jitter_ddp", "Jitter (ddp)", "jitterDdp"),
  share("shimmer_local", "Shimmer (local)", "shimmerLocal"),
  column("voice", "cpps_db", "CPPS", "dB", 2, (m) => m.cpps),
  voice("shimmer_local_db", "Shimmer (local, dB)", "dB", 3, "shimmerLocalDb"),
  share("shimmer_apq3", "Shimmer (apq3)", "shimmerApq3"),
  share("shimmer_apq5", "Shimmer (apq5)", "shimmerApq5"),
  share("shimmer_apq11", "Shimmer (apq11)", "shimmerApq11"),
  share("shimmer_dda", "Shimmer (dda)", "shimmerDda"),
  voice("pulses", "Pulses", "", 0, "pulses"),
  voice("periods", "Periods", "", 0, "periods"),
  share("unvoiced", "Unvoiced frames", "unvoicedFraction", 2),
  voice("voice_breaks", "Voice breaks", "", 0, "voiceBreaks"),
  share("voice_break", "Degree of voice breaks", "voiceBreakFraction", 2),
  voice("nhr", "NHR", "", 4, "meanNhr"),
  voice("h1_h2_points_db", "H1−H2, points", "dB", 2, "h1MinusH2Points"),
  voice("h1_h2_curve_db", "H1−H2, curve", "dB", 2, "h1MinusH2Curve"),
  column("voice", "harmonicity_without_silence_db", "Harmonicity, without silence", "dB", 2, (m) => m.harmonicity),
];

/** `labelled`: rows are labelled intervals, usually segments, so the formants come first. */
export function columnsFor(groups: ReadonlySet<ColumnGroup>, unit: PitchUnit, labelled: boolean): Column[] {
  const all = labelled ? [...FORMANTS, ...pitch(unit), ...OTHERS, ...FURTHER] : [...pitch(unit), ...FORMANTS, ...OTHERS, ...FURTHER];
  return all.filter((c) => groups.has(c.group));
}

const quoted = (s: string) => (/[",\r\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s);
const cell = (v: string | number | null) => (typeof v === "string" ? quoted(v) : exact(v));

/** RFC 4180, with a byte order mark so that Excel reads IPA correctly. */
export const csv = (rows: (string | number | null)[][]): string => `﻿${rows.map((r) => r.map(cell).join(",")).join("\r\n")}\r\n`;

export interface MeasuredPart {
  file: string;
  tier?: string;
  label?: string;
  from: number;
  to: number;
  measurements: Measurements | null;
  /** For the group "spectrum". */
  more?: MoreMeasurements | null;
  problem?: string;
}

export function measurementsCsv(parts: MeasuredPart[], groups: ReadonlySet<ColumnGroup>, unit: PitchUnit): string {
  const labelled = parts.some((p) => p.label !== undefined);
  const columns = columnsFor(groups, unit, labelled);
  const problems = parts.some((p) => p.problem);
  const head = ["file", ...(labelled ? ["tier", "label"] : []), "start_s", "end_s", "duration_s", ...columns.map((c) => c.id), ...(problems ? ["problem"] : [])];
  return csv([
    head,
    ...parts.map((p) => [
      p.file,
      ...(labelled ? [p.tier ?? "", p.label ?? ""] : []),
      ...(p.measurements || !p.problem ? [p.from, p.to, p.to - p.from] : [null, null, null]),
      ...columns.map((c) => (p.measurements ? c.value(p.measurements, p.more) : null)),
      ...(problems ? [p.problem ?? ""] : []),
    ]),
  ]);
}
