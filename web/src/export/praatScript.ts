// A script for Praat 7 that repeats the measurements in the panel.
import type { Band, CppsSettings, FormantMethod, FormantSettings, FormantTracking, HarmonicitySettings, IntensitySettings, MoreSettings, PitchMethod, PitchSettings, Settings, SpectrogramSettings, TrendFit, VoiceSettings, WindowShape } from "../engine/types";
import { isAutomatic } from "../doc/doc";
import type { Range } from "../view/timeline";

type Argument = number | string | boolean | null;

/** Praat writes `yes` and `no` for check boxes, and 0 for an automatic time step. */
const argument = (a: Argument): string => {
  if (a === null) return "0";
  if (typeof a === "boolean") return a ? '"yes"' : '"no"';
  return typeof a === "number" ? String(a) : `"${a.replaceAll('"', '""')}"`;
};
const command = (name: string, ...args: Argument[]) => (args.length ? `${name}: ${args.map(argument).join(", ")}` : name);

const PITCH_COMMANDS: Record<PitchMethod, string> = {
  filteredAc: "To Pitch (filtered autocorrelation)",
  rawAc: "To Pitch (raw autocorrelation)",
  filteredCc: "To Pitch (filtered cross-correlation)",
  rawCc: "To Pitch (raw cross-correlation)",
};

export function pitchCommand(p: PitchSettings): string {
  const filtered = p.method === "filteredAc" || p.method === "filteredCc";
  return command(
    PITCH_COMMANDS[p.method],
    p.timeStep, p.floor, p.ceiling, p.maxCandidates, p.veryAccurate,
    ...(filtered ? [p.attenuationAtTop] : []),
    p.silenceThreshold, p.voicingThreshold, p.octaveCost, p.octaveJumpCost, p.voicedUnvoicedCost,
  );
}
const FORMANT_COMMANDS: Record<FormantMethod, string> = { burg: "burg", burgKeepAll: "keep all", splitLevinson: "sl", robust: "robust" };
/** The commands that end with the Formant selected. */
export function formantCommands(f: FormantSettings): string[] {
  const analysis = [f.timeStep, f.maxFormants, f.ceiling, f.windowLength, f.preEmphasisFrom];
  const robust = f.method === "robust" ? [f.robust.deviations, f.robust.maxIterations, f.robust.tolerance] : [];
  const finder = f.automaticCeiling?.finder;
  if (!f.automaticCeiling || !finder) return [`formant = ${command(`To Formant (${FORMANT_COMMANDS[f.method]})`, ...analysis, ...robust)}`];
  const weights = [finder.qWeight, finder.frequencyChangeWeight, finder.stressWeight, finder.ceilingChangeWeight, finder.intensityModulationStep, finder.windowLength];
  return [
    `path = ${command(`To FormantPath (${FORMANT_COMMANDS[f.method]})`, f.timeStep ?? 0.005, ...analysis.slice(1), ...robust, f.automaticCeiling.step, f.automaticCeiling.steps)}`,
    `Path finder: ${weights.join(", ")}, { ${finder.fit.coefficients.join(", ")} }, ${finder.fit.power}`,
    "formant = Extract Formant",
  ];
}
export const intensityCommand = (i: IntensitySettings) => command("To Intensity", i.floor, i.timeStep, i.subtractMean);
export const harmonicityCommand = (h: HarmonicitySettings) =>
  command(`To Harmonicity (${h.crossCorrelation ? "cc" : "ac"})`, h.timeStep, h.floor, h.silenceThreshold, h.periodsPerWindow);
const trackCommand = (t: FormantTracking) =>
  command("Track", t.tracks, ...t.references, t.frequencyCost, t.bandwidthCost, t.transitionCost);
const SHAPES: Record<WindowShape, string> = {
  square: "square (rectangular)",
  hamming: "Hamming (raised sine-squared)",
  bartlett: "Bartlett (triangular)",
  welch: "Welch (parabolic)",
  hanning: "Hanning (sine-squared)",
  gaussian: "Gaussian",
};
export const spectrogramCommand = (s: SpectrogramSettings) =>
  command("To Spectrogram", s.windowLength, s.maxFrequency, s.timeStep, s.frequencyStep, SHAPES[s.windowShape]);
const cepstrogramCommand = (c: CppsSettings) => command("To PowerCepstrogram", c.floor, c.timeStep, c.maxFrequency, c.preEmphasisFrom);
/** Praat's names. */
export const FITS: Record<TrendFit, string> = {
  robust: "Robust",
  leastSquares: "Least squares",
  robustSlow: "Robust slow",
  robustSiegel: "Robust (Siegel)",
};
const cppsCommand = (c: CppsSettings) =>
  command(
    "Get CPPS",
    c.subtractTrendBeforeSmoothing, c.timeAveraging, c.quefrencyAveraging, c.peakFloor, c.peakCeiling, c.tolerance, c.interpolation,
    c.trendFrom, c.trendTo, c.trend === "straight" ? "Straight" : "Exponential decay", FITS[c.fit],
  );
const voiceReportCommand = (v: VoiceSettings, t: string) =>
  `Voice report: ${t}, ${[v.floor, v.ceiling, v.maxPeriodFactor, v.maxAmplitudeFactor, v.silenceThreshold, v.voicingThreshold].join(", ")}`;

/** The analysis behind the voice report: `standard` is Praat's raw cross-correlation. */
const voicePitch = (v: VoiceSettings, standard: PitchSettings): PitchSettings => ({
  ...standard,
  floor: v.floor,
  ceiling: v.ceiling,
  silenceThreshold: v.silenceThreshold,
  voicingThreshold: v.voicingThreshold,
});

/** `ltas`: bandwidth of the long-term average spectrum, null to leave it out. `corrected`: the file with the corrected pitch, and whether pulses were corrected. `more`: for bands and slopes of the spectrum and the glottal-to-noise excitation ratio. */
export function praatScript(file: string, settings: Settings, rawCc: PitchSettings, range: Range | null, ltas: number | null = null, corrected: { pitch: string | null; pulses: boolean } = { pitch: null, pulses: false }, more: MoreSettings | null = null): string {
  const cursor = range !== null && range.from === range.to;
  const lines: string[] = [];
  const say = (label: string, query: string) => lines.push(`value = ${query}`, `appendInfoLine: "${label}", tab$, value`);
  const part = (title: string) => lines.push("", `# ${title}`);

  lines.push(
    "# Praat 7 script with the settings used in Parla.",
    "# Put it in the same folder as the recording, or change the file name.",
    `sound = Read from file: ${argument(file)}`,
    'writeInfoLine: "Measure", tab$, "Value"',
  );
  if (cursor) lines.push(`time = ${range.from}`);
  else if (range) lines.push(`start = ${range.from}`, `end = ${range.to}`);
  else lines.push("start = Get start time", "end = Get end time");

  part("Pitch");
  if (corrected.pitch) {
    lines.push("# The pitch was corrected by hand, which a script cannot repeat. Export the corrected pitch and put it beside this script.");
    lines.push(`pitch = Read from file: ${argument(corrected.pitch)}`);
  } else lines.push("selectObject: sound", `pitch = ${pitchCommand(settings.pitch)}`);
  if (cursor) say("Pitch (Hz)", 'Get value at time: time, "Hertz", "linear"');
  else {
    say("Mean pitch (Hz)", 'Get mean: start, end, "Hertz"');
    say("Median pitch (Hz)", 'Get quantile: start, end, 0.5, "Hertz"');
    say("Standard deviation of pitch (Hz)", 'Get standard deviation: start, end, "Hertz"');
    say("Minimum pitch (Hz)", 'Get minimum: start, end, "Hertz", "parabolic"');
    say("Maximum pitch (Hz)", 'Get maximum: start, end, "Hertz", "parabolic"');
    if (!range) {
      say("Mean absolute slope of pitch (Hz/s)", 'Get mean absolute slope: "Hertz"');
      say("Slope of pitch without octave jumps (st/s)", "Get slope without octave jumps");
    }
  }

  part("Formants");
  const { tracking, automaticCeiling, audapter } = settings.formant;
  if (audapter) lines.push("# In Parla, the formants were found with the method of Audapter. Praat does not have it, so here they are found with that of Praat.");
  if (automaticCeiling?.choices.length) {
    lines.push("# In Parla, the ceiling was chosen by hand in a part of the recording. Praat can do that in a FormantPath (Set path),");
    lines.push("# but it cannot extract the formants afterwards, so the formants here are without that choice and can differ.");
  }
  lines.push("selectObject: sound", ...formantCommands(settings.formant));
  if (tracking) lines.push("untracked = formant", `formant = ${trackCommand(tracking)}`);
  lines.push("for n to 5");
  const formant = (label: string, query: string) =>
    lines.push(`    value = ${query}`, `    appendInfoLine: "${label.replace("N", `", n, "`)}", tab$, value`);
  if (cursor) {
    formant("FN (Hz)", 'Get value at time: n, time, "hertz", "linear"');
    formant("Bandwidth of FN (Hz)", 'Get bandwidth at time: n, time, "hertz", "linear"');
  } else {
    formant("Mean FN (Hz)", 'Get mean: n, start, end, "hertz"');
    formant("Median FN (Hz)", 'Get quantile: n, start, end, "hertz", 0.5');
    formant("Standard deviation of FN (Hz)", 'Get standard deviation: n, start, end, "hertz"');
    formant("Median bandwidth of FN (Hz)", 'Get quantile of bandwidth: n, start, end, "hertz", 0.5');
    formant("Minimum FN (Hz)", 'Get minimum: n, start, end, "hertz", "parabolic"');
    formant("Time of minimum FN (s)", 'Get time of minimum: n, start, end, "hertz", "parabolic"');
    formant("Maximum FN (Hz)", 'Get maximum: n, start, end, "hertz", "parabolic"');
    formant("Time of maximum FN (s)", 'Get time of maximum: n, start, end, "hertz", "parabolic"');
    lines.push(
      "    slope# = { undefined }",
      '    slope# = nocheck List formant slope: n, start, end, "Parabolic"',
      "    if size (slope#) = 0",
      "        slope# = { undefined }",
      "    endif",
      '    appendInfoLine: "Slope of F", n, " (Hz/s)", tab$, slope# [1]',
    );
  }
  lines.push("endfor");

  part("Intensity");
  lines.push("selectObject: sound", `intensity = ${intensityCommand(settings.intensity)}`);
  if (cursor) say("Intensity (dB)", 'Get value at time: time, "cubic"');
  else {
    say("Mean intensity (dB)", 'Get mean: start, end, "energy"');
    say("Minimum intensity (dB)", 'Get minimum: start, end, "parabolic"');
    say("Maximum intensity (dB)", 'Get maximum: start, end, "parabolic"');
  }

  part("Harmonicity");
  lines.push("selectObject: sound", `harmonicity = ${harmonicityCommand(settings.harmonicity)}`);
  if (cursor) say("Harmonics-to-noise ratio (dB)", 'Get value at time: time, "linear"');
  else say("Mean harmonics-to-noise ratio (dB)", "Get mean: start, end");

  if (!cursor) {
    part("Smoothed cepstral peak prominence");
    lines.push(
      "selectObject: sound",
      'part = Extract part: start, end, "rectangular", 1, "no"',
      `cepstrogram = ${cepstrogramCommand(settings.cpps)}`,
    );
    if (settings.cpps.fit === "robustSlow") {
      lines.push('# With "Robust slow", Praat 7.0.04 itself gives a different value on each run; in a short selection they were 0.9 dB apart.');
      lines.push("# With each of its other three fit methods, it repeats its value.");
    }
    say("CPPS (dB)", cppsCommand(settings.cpps));

    part("Spectral moments");
    lines.push("selectObject: part", 'spectrum = To Spectrum: "yes"');
    say("Centre of gravity (Hz)", "Get centre of gravity: 2");
    say("Standard deviation of the spectrum (Hz)", "Get standard deviation: 2");
    say("Skewness", "Get skewness: 2");
    say("Kurtosis", "Get kurtosis: 2");

    if (more) {
      const { spectrum: bands, ltas: average, voicedLtas: voiced, gne } = more;
      const pair = ({ from, to }: Band) => `${from}, ${to}`;
      say("Energy of the band (Pa2 s)", `Get band energy: ${pair(bands.band)}`);
      say("Density in the band (Pa2/Hz2)", `Get band density: ${pair(bands.band)}`);
      say("High minus low band, energy (dB)", `Get band energy difference: ${pair(bands.low)}, ${pair(bands.high)}`);
      say("High minus low band, density (dB)", `Get band density difference: ${pair(bands.low)}, ${pair(bands.high)}`);

      part("Slope, peak and trend of the long-term average spectrum");
      lines.push(
        "selectObject: part",
        average.voiced
          ? `average = To Ltas (pitch-corrected): ${[voiced.pitchFloor, voiced.pitchCeiling, voiced.maxFrequency, voiced.bandwidth, voiced.shortestPeriod, voiced.longestPeriod, voiced.maxPeriodFactor].join(", ")}`
          : `average = To Ltas: ${average.bandwidth}`,
      );
      const averaging = average.averaging === "db" ? "dB" : average.averaging;
      say("LTAS slope (dB)", `Get slope: ${pair(average.low)}, ${pair(average.high)}, "${averaging}"`);
      say("LTAS peak height (dB)", `Get local peak height: ${pair(average.environment)}, ${pair(average.peak)}, "${averaging}"`);
      const { band, logarithmic, fit } = average.trend;
      lines.push(
        `trend$ = Report spectral trend: ${pair(band)}, "${logarithmic ? "logarithmic" : "linear"}", "${fit === "robust" ? "robust" : "least squares"}"`,
        "appendInfo: trend$",
      );

      part("Glottal-to-noise excitation ratio");
      lines.push("selectObject: part", `gne = To Harmonicity (gne): ${gne.minFrequency}, ${gne.maxFrequency}, ${gne.bandwidth}, ${gne.step}`);
      say("Glottal-to-noise excitation ratio", "Get maximum");
      lines.push("removeObject: average, gne");
    }

    if (ltas !== null) {
      part("Long-term average spectrum");
      lines.push(
        "selectObject: part",
        `ltas = ${command("To Ltas", ltas)}`,
        "bands = Get number of bins",
        "for band to bands",
        "    frequency = Get frequency from bin number: band",
        "    value = Get value in bin: band",
        '    appendInfoLine: "Long-term average at ", frequency, " Hz (dB/Hz)", tab$, value',
        "endfor",
      );
    }

    part("Voice report: jitter, shimmer, harmonics-to-noise ratio, voice breaks");
    if (corrected.pulses) lines.push("# Pulses were corrected by hand in Parla; here they are as measured, so jitter and shimmer can differ.");
    lines.push(
      "selectObject: sound",
      `voicePitch = ${pitchCommand(voicePitch(settings.voice, rawCc))}`,
      "selectObject: sound, voicePitch",
      "pulses = To PointProcess (cc)",
      "selectObject: sound, voicePitch, pulses",
      `report$ = ${voiceReportCommand(settings.voice, "start, end")}`,
      'appendInfoLine: ""',
      "appendInfo: report$",
    );
  }

  lines.push(
    "",
    `removeObject: pitch, formant, intensity, harmonicity${tracking ? ", untracked" : ""}${isAutomatic(settings.formant) ? ", path" : ""}${cursor ? "" : `, part, cepstrogram, spectrum, ${ltas === null ? "" : "ltas, "}voicePitch, pulses`}`,
    "",
  );
  lines.push(
    "# Spectrogram, to view or paint",
    "selectObject: sound",
    `spectrogram = ${spectrogramCommand(settings.spectrogram)}`,
    "",
  );
  return lines.join("\n");
}
