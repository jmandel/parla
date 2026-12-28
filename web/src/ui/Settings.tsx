// The settings of each analysis, with the names Praat uses. Defaults come from the engine.
import { useId } from "react";
import { edit, finishGesture } from "../actions";
import type { AutomaticCeiling, Band, FormantMethod, FormantTracking, LpcMethod, LpcSettings, PathFinder, PitchMethod, RobustSettings, Settings } from "../engine/types";
import { FITS } from "../export/praatScript";
import {
  type Doc, DYNAMIC_RANGE, type Picture, SPEAKERS, type SettingsGroup, type Speaker, isAutomatic, isStandard, speakerFor, standardFor, withAutomaticCeiling, withCeiling,
  withSetting, withSpeaker,
} from "../doc/doc";
import { store, useApp } from "../store";
import { AudapterSwitch } from "./Audapter";
import { Field, NumberInput } from "./controls";

interface NumberField {
  key: string;
  label: string;
  unit?: string;
  positive?: boolean;
  min?: number;
  max?: number;
  integer?: boolean;
  auto?: boolean;
}
interface CheckField {
  key: string;
  label: string;
  check: true;
}
interface ChoiceField {
  key: string;
  label: string;
  choices: [value: string | boolean, label: string][];
}
type FieldSpec = NumberField | CheckField | ChoiceField;

const s = "s";
const Hz = "Hz";

function fields(group: SettingsGroup, settings: Settings): FieldSpec[] {
  switch (group) {
    case "pitch": {
      const filtered = settings.pitch.method.startsWith("filtered");
      return [
        { key: "floor", label: "Pitch floor", unit: Hz, positive: true },
        { key: "ceiling", label: filtered ? "Pitch top" : "Pitch ceiling", unit: Hz, positive: true },
        { key: "timeStep", label: "Time step", unit: s, positive: true, auto: true },
        { key: "maxCandidates", label: "Maximum candidates", min: 2, max: 100, integer: true },
        { key: "veryAccurate", label: "Very accurate", check: true },
        ...(filtered ? [{ key: "attenuationAtTop", label: "Attenuation at top", positive: true, max: 1 }] : []),
        { key: "silenceThreshold", label: "Silence threshold", min: 0 },
        { key: "voicingThreshold", label: "Voicing threshold", min: 0 },
        { key: "octaveCost", label: "Octave cost", min: 0 },
        { key: "octaveJumpCost", label: "Octave-jump cost", min: 0 },
        { key: "voicedUnvoicedCost", label: "Voiced/\u200Bunvoiced cost", min: 0 },
      ];
    }
    case "formant":
      return [
        { key: "ceiling", label: isAutomatic(settings.formant) ? "Middle ceiling" : "Formant ceiling", unit: Hz, positive: true },
        { key: "maxFormants", label: "Number of formants", min: 1, max: 10 },
        { key: "windowLength", label: "Window length", unit: s, positive: true },
        { key: "timeStep", label: "Time step", unit: s, positive: true, auto: true },
        { key: "preEmphasisFrom", label: "Pre-emphasis from", unit: Hz, positive: true },
      ];
    case "intensity":
      return [
        { key: "floor", label: "Pitch floor", unit: Hz, positive: true },
        { key: "timeStep", label: "Time step", unit: s, positive: true, auto: true },
        { key: "subtractMean", label: "Subtract mean", check: true },
      ];
    case "harmonicity":
      return [
        { key: "crossCorrelation", label: "Method", choices: [[true, "Cross-correlation"], [false, "Autocorrelation"]] },
        { key: "timeStep", label: "Time step", unit: s, positive: true },
        { key: "floor", label: "Pitch floor", unit: Hz, positive: true },
        { key: "silenceThreshold", label: "Silence threshold", min: 0 },
        { key: "periodsPerWindow", label: "Periods per window", positive: true },
      ];
    case "voice":
      return [
        { key: "floor", label: "Pitch floor", unit: Hz, positive: true },
        { key: "ceiling", label: "Pitch ceiling", unit: Hz, positive: true },
        { key: "maxPeriodFactor", label: "Maximum period factor", positive: true },
        { key: "maxAmplitudeFactor", label: "Maximum amplitude factor", positive: true },
        { key: "silenceThreshold", label: "Silence threshold", min: 0 },
        { key: "voicingThreshold", label: "Voicing threshold", min: 0 },
      ];
    case "cpps":
      return [
        { key: "floor", label: "Pitch floor", unit: Hz, positive: true },
        { key: "timeStep", label: "Time step", unit: s, positive: true },
        { key: "maxFrequency", label: "Maximum frequency", unit: Hz, positive: true },
        { key: "preEmphasisFrom", label: "Pre-emphasis from", unit: Hz, positive: true },
        { key: "subtractTrendBeforeSmoothing", label: "Subtract trend before smoothing", check: true },
        { key: "timeAveraging", label: "Time averaging window", unit: s, min: 0 },
        { key: "quefrencyAveraging", label: "Quefrency averaging window", unit: s, min: 0 },
        { key: "peakFloor", label: "Peak search from", unit: Hz, positive: true },
        { key: "peakCeiling", label: "Peak search to", unit: Hz, positive: true },
        { key: "tolerance", label: "Tolerance", positive: true, max: 1 },
        { key: "trendFrom", label: "Trend line from", unit: s, min: 0 },
        { key: "trendTo", label: "Trend line to (0 = end)", unit: s, min: 0 },
        { key: "trend", label: "Trend line", choices: [["straight", "Straight"], ["exponentialDecay", "Exponential decay"]] },
        { key: "fit", label: "Fit method", choices: Object.entries(FITS) },
        {
          key: "interpolation",
          label: "Peak interpolation",
          choices: [["none", "None"], ["parabolic", "Parabolic"], ["cubic", "Cubic"], ["sinc70", "Sinc70"], ["sinc700", "Sinc700"]],
        },
      ];
    case "spectrogram":
      return [
        {
          key: "windowShape",
          label: "Window shape",
          choices: [
            ["gaussian", "Gaussian"], ["square", "Square"], ["hamming", "Hamming"], ["bartlett", "Bartlett"], ["welch", "Welch"], ["hanning", "Hanning"],
          ],
        },
        { key: "windowLength", label: "Window length", unit: s, positive: true },
        { key: "maxFrequency", label: "Maximum frequency", unit: Hz, positive: true },
        { key: "frequencyStep", label: "Frequency step", unit: Hz, positive: true },
      ];
  }
}

export const METHODS: Record<PitchMethod, string> = {
  filteredAc: "Filtered autocorrelation",
  rawAc: "Raw autocorrelation",
  filteredCc: "Filtered cross-correlation",
  rawCc: "Raw cross-correlation",
};

const GROUPS: { group: SettingsGroup; label: string }[] = [
  { group: "spectrogram", label: "Spectrogram" },
  { group: "pitch", label: "Pitch" },
  { group: "formant", label: "Formants" },
  { group: "intensity", label: "Intensity" },
  { group: "voice", label: "Voice quality" },
  { group: "cpps", label: "CPPS" },
  { group: "harmonicity", label: "Harmonicity" },
];

type Change = (f: (d: Doc) => Doc, gesture?: string) => void;

/** Praat's "Track": its numbers appear once there are tracks. */
function Tracking({ doc, standard, change, finish }: { doc: Doc; standard: FormantTracking; change: Change; finish: () => void }) {
  const { tracking } = doc.settings.formant;
  const set = (patch: Partial<FormantTracking> | null, gesture?: string) =>
    change((d) => withSetting(d, "formant", { tracking: patch && { ...(d.settings.formant.tracking ?? standard), ...patch } }), gesture);
  const number = (label: string, unit: string, value: number, key: string, patch: (v: number) => Partial<FormantTracking>) => (
    <Field key={key} label={label} unit={unit}>
      {(id) => <NumberInput id={id} value={value} min={0} onDone={finish} onChange={(v) => set(patch(v!), `tracking.${key}`)} />}
    </Field>
  );
  return (
    <>
      <Field label="Tracks">
        {(id) => (
          <select id={id} value={tracking?.tracks ?? 0} onChange={(e) => set(Number(e.target.value) ? { tracks: Number(e.target.value) } : null)}>
            <option value={0}>None</option>
            {[1, 2, 3, 4, 5].map((n) => (
              <option key={n} value={n}>{n}</option>
            ))}
          </select>
        )}
      </Field>
      {tracking && (
        <>
          {tracking.references.slice(0, tracking.tracks).map((hz, i) =>
            number(`Reference F${i + 1}`, Hz, hz, `reference${i}`, (v) => ({ references: tracking.references.map((r, k) => (k === i ? v : r)) })),
          )}
          {number("Frequency cost per kHz", "", tracking.frequencyCost, "frequencyCost", (frequencyCost) => ({ frequencyCost }))}
          {number("Bandwidth cost", "", tracking.bandwidthCost, "bandwidthCost", (bandwidthCost) => ({ bandwidthCost }))}
          {number("Transition cost per octave", "", tracking.transitionCost, "transitionCost", (transitionCost) => ({ transitionCost }))}
        </>
      )}
    </>
  );
}

const FORMANT_METHODS: Record<FormantMethod, string> = {
  burg: "Burg",
  burgKeepAll: "Burg, keep all",
  splitLevinson: "Split Levinson",
  robust: "Robust",
};

interface NumberRowProps {
  label: string;
  unit?: string;
  value: number;
  finish: () => void;
  onChange: (v: number) => void;
  min?: number;
  max?: number;
  positive?: boolean;
  integer?: boolean;
}
const NumberRow = ({ label, unit, finish, onChange, ...rest }: NumberRowProps) => (
  <Field label={label} unit={unit}>{(id) => <NumberInput id={id} {...rest} onDone={finish} onChange={(v) => onChange(v!)} />}</Field>
);

/** Weighted linear prediction: samples far from what is predicted count less. */
function Robust({ value, finish, set }: { value: RobustSettings; finish: () => void; set: (patch: Partial<RobustSettings>, key: string) => void }) {
  return (
    <>
      <NumberRow label="Standard deviations" value={value.deviations} positive finish={finish} onChange={(deviations) => set({ deviations }, "deviations")} />
      <NumberRow label="Maximum iterations" value={value.maxIterations} min={1} max={100} integer finish={finish} onChange={(maxIterations) => set({ maxIterations }, "maxIterations")} />
      <NumberRow label="Tolerance" value={value.tolerance} positive finish={finish} onChange={(tolerance) => set({ tolerance }, "tolerance")} />
    </>
  );
}

const WEIGHTS: [key: keyof PathFinder, label: string][] = [
  ["qWeight", "Q weight"],
  ["frequencyChangeWeight", "Frequency change weight"],
  ["stressWeight", "Stress weight"],
  ["ceilingChangeWeight", "Ceiling change weight"],
];

/** The ceilings that are tried, and what decides between them, with Praat's names. */
function Ceilings({ value, finish, set }: { value: AutomaticCeiling; finish: () => void; set: (patch: Partial<AutomaticCeiling>, key: string) => void }) {
  const { finder } = value;
  const find = (patch: Partial<PathFinder>, key: string) => set({ finder: { ...finder!, ...patch } }, key);
  return (
    <>
      <NumberRow label="Ceiling step fraction" value={value.step} positive max={0.5} finish={finish} onChange={(step) => set({ step, choices: [] }, "step")} />
      <NumberRow label="Steps up and down" value={value.steps} min={1} max={20} integer finish={finish} onChange={(steps) => set({ steps, choices: [] }, "steps")} />
      {finder && (
        <>
          {WEIGHTS.map(([key, label]) => (
            <NumberRow key={key} label={label} value={finder[key] as number} min={0} max={1} finish={finish} onChange={(v) => find({ [key]: v }, key)} />
          ))}
          <NumberRow label="Intensity modulation step" unit="dB" value={finder.intensityModulationStep} positive finish={finish}
            onChange={(intensityModulationStep) => find({ intensityModulationStep }, "intensityModulationStep")} />
          <NumberRow label="Path window length" unit={s} value={finder.windowLength} positive finish={finish} onChange={(windowLength) => find({ windowLength }, "windowLength")} />
        </>
      )}
    </>
  );
}

const LPC_METHODS: Record<LpcMethod, string> = {
  burg: "Burg",
  autocorrelation: "Autocorrelation",
  covariance: "Covariance",
  marple: "Marple",
  robust: "Robust",
};

/** For the third type of Spectrum, where the order is. */
function LinearPrediction({ doc, change, finish }: { doc: Doc; change: Change; finish: () => void }) {
  const standard = useApp((x) => x.defaults?.lpc);
  const { lpc } = doc;
  if (!standard) return null;
  const same = isStandard({ ...lpc, maxFrequency: 0, order: 0 }, { ...standard, maxFrequency: 0, order: 0 }) && lpc.maxFrequency === doc.settings.formant.ceiling;
  const set = (patch: Partial<LpcSettings>, key: string) => change((d) => ({ ...d, lpc: { ...d.lpc, ...patch } }), `lpc.${key}`);
  return (
    <details className="group">
      <summary>
        Linear prediction
        {!same && <span className="detail">changed</span>}
      </summary>
      <Field label="Method">
        {(id) => (
          <select id={id} value={lpc.method} onChange={(e) => set({ method: e.target.value as LpcMethod }, "method")}>
            {Object.entries(LPC_METHODS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        )}
      </Field>
      <NumberRow label="Window length" unit={s} value={lpc.windowLength} positive finish={finish} onChange={(windowLength) => set({ windowLength }, "windowLength")} />
      <NumberRow label="Time step" unit={s} value={lpc.timeStep} positive finish={finish} onChange={(timeStep) => set({ timeStep }, "timeStep")} />
      <NumberRow label="Pre-emphasis from" unit={Hz} value={lpc.preEmphasisFrom} positive finish={finish} onChange={(preEmphasisFrom) => set({ preEmphasisFrom }, "preEmphasisFrom")} />
      <Field label="Highest frequency" unit={Hz}>
        {(id) => <NumberInput id={id} value={lpc.maxFrequency} positive empty="all" onDone={finish} onChange={(maxFrequency) => set({ maxFrequency }, "maxFrequency")} />}
      </Field>
      {lpc.method === "marple" && (
        <>
          <NumberRow label="Tolerance 1" value={lpc.tolerance1} positive finish={finish} onChange={(tolerance1) => set({ tolerance1 }, "tolerance1")} />
          <NumberRow label="Tolerance 2" value={lpc.tolerance2} positive finish={finish} onChange={(tolerance2) => set({ tolerance2 }, "tolerance2")} />
        </>
      )}
      {lpc.method === "robust" && <Robust value={lpc.robust} finish={finish} set={(patch, key) => set({ robust: { ...lpc.robust, ...patch } }, key)} />}
      {!same && (
        <button type="button" className="link" onClick={() => change((d) => ({ ...d, lpc: { ...standard, order: d.lpc.order, maxFrequency: d.settings.formant.ceiling } }))}>Standard settings</button>
      )}
    </details>
  );
}

const PICTURES: Record<Picture, string> = {
  spectrogram: "Spectrogram",
  bark: "Bark spectrogram",
  mel: "Mel spectrogram",
  cochleagram: "Cochleagram",
  mfcc: "MFCC",
};

/** For the pictures in the place of the spectrogram, with Praat's names. */
function PictureSettings({ doc, change, finish }: { doc: Doc; change: Change; finish: () => void }) {
  const { picture, auditory } = doc;
  if (picture === "spectrogram") return null;
  const own = auditory[picture] as unknown as Record<string, number | null>;
  const set = (key: string, v: number | null) => change((d) => ({ ...d, auditory: { ...d.auditory, [picture]: { ...d.auditory[picture], [key]: v } } }), `${picture}.${key}`);
  const unit = picture === "bark" ? "bark" : "mel";
  const list: [key: string, label: string, unit: string, integer?: boolean][] =
    picture === "cochleagram"
      ? [["timeStep", "Time step", s], ["resolution", "Frequency resolution", "bark"], ["windowLength", "Window length", s], ["forwardMasking", "Forward-masking time", s]]
      : [
          ...(picture === "mfcc" ? [["coefficients", "Number of coefficients", "", true] as [string, string, string, boolean]] : []),
          ["windowLength", "Window length", s], ["timeStep", "Time step", s], ["first", "First filter", unit], ["spacing", "Distance between filters", unit],
        ];
  return (
    <>
      {list.map(([key, label, u, integer]) => (
        <Field key={key} label={label} unit={u}>
          {(id) => <NumberInput id={id} value={own[key]!} integer={integer} positive={key !== "forwardMasking"} min={key === "forwardMasking" ? 0 : undefined} onDone={finish} onChange={(v) => set(key, v)} />}
        </Field>
      ))}
      {picture !== "cochleagram" && (
        <Field label="Maximum frequency" unit={unit}>
          {(id) => <NumberInput id={id} value={own.highest!} positive empty="all" onDone={finish} onChange={(v) => set("highest", v)} />}
        </Field>
      )}
    </>
  );
}

function Group({ group, label, doc, change, finish, experiments }: { group: SettingsGroup; label: string; doc: Doc; change: Change; finish: () => void; experiments: boolean }) {
  const defaults = useApp((x) => x.defaults);
  if (!defaults) return null;
  const { settings } = doc;
  const values = settings[group] as unknown as Record<string, number | null | boolean | string>;
  const nested = (name: "robust" | "automaticCeiling", key: string, patch: object) =>
    change((d) => withSetting(d, "formant", { [name]: { ...d.settings.formant[name], ...patch } }), `${group}.${name}.${key}`);
  const set = (key: string, v: unknown) =>
    change((d) => (group === "formant" && key === "ceiling" ? withCeiling(d, v as number) : withSetting(d, group, { [key]: v })), `${group}.${key}`);
  const { automaticCeiling, method, robust } = settings.formant;
  const standard =
    isStandard(values, standardFor(defaults, settings, group)) && (group !== "spectrogram" || (doc.dynamicRange === DYNAMIC_RANGE && doc.picture === "spectrogram"));
  const otherPicture = group === "spectrogram" && doc.picture !== "spectrogram";
  return (
    <details className="group">
      <summary>
        {label}
        {!standard && <span className="detail">changed</span>}
      </summary>
      {group === "pitch" && (
        <Field label="Method">
          {(id) => (
            <select
              id={id}
              value={settings.pitch.method}
              onChange={(e) => {
                const method = e.target.value as PitchMethod;
                change((d) => withSetting(d, "pitch", defaults.pitch[method]));
              }}
            >
              {Object.entries(METHODS).map(([k, v]) => (
                <option key={k} value={k}>{v}</option>
              ))}
            </select>
          )}
        </Field>
      )}
      {group === "spectrogram" && (
        <Field label="Show">
          {(id) => (
            <select id={id} value={doc.picture} onChange={(e) => change((d) => ({ ...d, picture: e.target.value as Picture }))}>
              {Object.entries(PICTURES).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </select>
          )}
        </Field>
      )}
      {otherPicture && <PictureSettings doc={doc} change={change} finish={finish} />}
      {group === "formant" && (
        <Field label="Method">
          {(id) => (
            <select id={id} value={method} onChange={(e) => set("method", e.target.value)}>
              {Object.entries(FORMANT_METHODS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </select>
          )}
        </Field>
      )}
      {(otherPicture ? [] : fields(group, settings)).map((f) => (
        <Field key={f.key} label={f.label} unit={"unit" in f ? f.unit : undefined}>
          {(id) => {
            const v = values[f.key];
            if ("check" in f) return <input id={id} type="checkbox" checked={v as boolean} onChange={(e) => set(f.key, e.target.checked)} />;
            if ("choices" in f) {
              return (
                <select id={id} value={String(v)} onChange={(e) => set(f.key, f.choices.find(([c]) => String(c) === e.target.value)![0])}>
                  {f.choices.map(([c, l]) => (
                    <option key={l} value={String(c)}>{l}</option>
                  ))}
                </select>
              );
            }
            return (
              <NumberInput
                id={id}
                value={v as number | null}
                onChange={(x) => set(f.key, x)}
                onDone={finish}
                min={f.min}
                max={f.max}
                positive={f.positive}
                integer={f.integer}
                empty={f.auto ? "auto" : undefined}
              />
            );
          }}
        </Field>
      ))}
      {group === "formant" && method === "robust" && <Robust value={robust} finish={finish} set={(patch, key) => nested("robust", key, patch)} />}
      {group === "formant" && automaticCeiling && <Ceilings value={automaticCeiling} finish={finish} set={(patch, key) => nested("automaticCeiling", key, patch)} />}
      {group === "formant" && <Tracking doc={doc} standard={defaults.tracking} change={change} finish={finish} />}
      {group === "formant" && experiments && <AudapterSwitch />}
      {group === "spectrogram" && doc.picture !== "mfcc" && (
        <Field label="Dynamic range" unit="dB">
          {(id) => (
            <NumberInput id={id} value={doc.dynamicRange} positive onDone={finish}
              onChange={(v) => change((d) => ({ ...d, dynamicRange: v! }), "dynamicRange")} />
          )}
        </Field>
      )}
      {!standard && (
        <button
          type="button"
          className="link"
          onClick={() =>
            change((d) => ({
              ...withSetting(d, group, standardFor(defaults, d.settings, group)),
              ...(group === "spectrogram" ? { dynamicRange: DYNAMIC_RANGE, picture: "spectrogram" as const, auditory: { ...defaults.auditory, mfcc: defaults.mfcc } } : {}),
            }))
          }
        >
          Standard settings
        </button>
      )}
    </details>
  );
}

/** "200 – 1000 Hz", both to be typed. */
export function BandInput({ label, value, set, finish = finishGesture }: { label: string; value: Band; set: (b: Band) => void; finish?: () => void }) {
  return (
    <div className="field band">
      <span>{label}</span>
      <span>
        <NumberInput label={`${label}, from, Hz`} value={value.from} min={0} onDone={finish} onChange={(from) => set({ ...value, from: from! })} /> –{" "}
        <NumberInput label={`${label}, to, Hz`} value={value.to} min={0} onDone={finish} onChange={(to) => set({ ...value, to: to! })} />
      </span>
      <span className="unit">Hz</span>
    </div>
  );
}

/** The bands for Batch, where the results are columns and not beside them. */
export function BandSettings({ doc, change, finish }: { doc: Doc; change: Change; finish: () => void }) {
  const { spectrum, ltas } = doc.more;
  const inSpectrum = (key: "band" | "low" | "high") => (b: Band) =>
    change((d) => ({ ...d, more: { ...d.more, spectrum: { ...d.more.spectrum, [key]: b } } }), `more.${key}`);
  const inAverage = (key: "low" | "high" | "peak" | "environment") => (b: Band) =>
    change((d) => ({ ...d, more: { ...d.more, ltas: { ...d.more.ltas, [key]: b } } }), `more.ltas.${key}`);
  const inTrend = (band: Band) => change((d) => ({ ...d, more: { ...d.more, ltas: { ...d.more.ltas, trend: { ...d.more.ltas.trend, band } } } }), "more.trend");
  return (
    <details className="group">
      <summary>Bands</summary>
      <BandInput label="Band" value={spectrum.band} set={inSpectrum("band")} finish={finish} />
      <BandInput label="Low band" value={spectrum.low} set={inSpectrum("low")} finish={finish} />
      <BandInput label="High band" value={spectrum.high} set={inSpectrum("high")} finish={finish} />
      <BandInput label="LTAS low band" value={ltas.low} set={inAverage("low")} finish={finish} />
      <BandInput label="LTAS high band" value={ltas.high} set={inAverage("high")} finish={finish} />
      <BandInput label="LTAS peak band" value={ltas.peak} set={inAverage("peak")} finish={finish} />
      <BandInput label="Around the peak" value={ltas.environment} set={inAverage("environment")} finish={finish} />
      <BandInput label="Trend line" value={ltas.trend.band} set={inTrend} finish={finish} />
    </details>
  );
}

/** The speaker, which is the formant ceiling by another name; the ceiling is shown with it. */
export function SpeakerSelect({ doc, change = edit, id }: { doc: Doc; change?: Change; id?: string }) {
  const standard = useApp((s) => s.defaults?.automaticCeiling);
  const { ceiling } = doc.settings.formant;
  const speaker = speakerFor(ceiling);
  const automatic = isAutomatic(doc.settings.formant);
  return (
    <select
      id={id}
      aria-label={id ? undefined : "Speaker"}
      title="Sets the formant ceiling"
      value={automatic ? "automatic" : (speaker ?? "")}
      onChange={(e) => change((d) => (e.target.value === "automatic" ? withAutomaticCeiling(d, standard!) : withSpeaker(d, e.target.value as Speaker)))}
    >
      {!speaker && <option value="" disabled>{ceiling} Hz</option>}
      {SPEAKERS.map((x) => (
        <option key={x.id} value={x.id}>{x.label}, {x.ceiling} Hz</option>
      ))}
      {standard && <option value="automatic">Automatic ceiling</option>}
    </select>
  );
}

export function SettingsList({ doc, change = edit, finish = finishGesture, picture = true, speaker = false, prediction = false }: {
  doc: Doc;
  change?: Change;
  finish?: () => void;
  /** Include the settings that only affect the picture. */
  picture?: boolean;
  /** Include the speaker, where there is no heading for the formants. */
  speaker?: boolean;
  /** Include those of linear prediction, and experiments: for the open recording. */
  prediction?: boolean;
}) {
  const open = useApp((s) => s.settingsOpen);
  const id = useId();
  const groups = GROUPS.filter((g) => picture || g.group !== "spectrogram");
  return (
    <section className="settings" aria-label="Settings">
      <h2>
        <button type="button" className="more" aria-expanded={open} aria-controls={id} onClick={() => store.set({ settingsOpen: !open })}>
          Settings
        </button>
      </h2>
      {speaker && <Field label="Speaker">{(field) => <SpeakerSelect id={field} doc={doc} change={change} />}</Field>}
      <div id={id} hidden={!open}>
        {open && groups.map((g) => <Group key={g.group} {...g} doc={doc} change={change} finish={finish} experiments={prediction} />)}
        {open && prediction && <LinearPrediction doc={doc} change={change} finish={finish} />}
      </div>
    </section>
  );
}
