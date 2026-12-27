// The settings of each analysis, with the names Praat uses. Defaults come from the engine.
import { useId } from "react";
import { edit, finishGesture } from "../actions";
import type { FormantTracking, PitchMethod, Settings } from "../engine/types";
import { FITS } from "../export/praatScript";
import {
  type Doc, DYNAMIC_RANGE, SPEAKERS, type SettingsGroup, type Speaker, asksForMale, ceilingOf, isStandard, speakerFor, standardFor, withSetting, withSpeaker,
} from "../doc/doc";
import { store, useApp } from "../store";
import { Field, NumberInput } from "./controls";
import { Icon } from "./icons";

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
        { key: "ceiling", label: "Formant ceiling", unit: Hz, positive: true },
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

function Group({ group, label, doc, change, finish }: { group: SettingsGroup; label: string; doc: Doc; change: Change; finish: () => void }) {
  const defaults = useApp((x) => x.defaults);
  if (!defaults) return null;
  const { settings } = doc;
  const values = settings[group] as unknown as Record<string, number | null | boolean | string>;
  const set = (key: string, v: unknown) => change((d) => withSetting(d, group, { [key]: v }), `${group}.${key}`);
  const standard =
    isStandard(values, standardFor(defaults, settings, group)) && (group !== "spectrogram" || doc.dynamicRange === DYNAMIC_RANGE);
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
      {fields(group, settings).map((f) => (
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
      {group === "formant" && <Tracking doc={doc} standard={defaults.tracking} change={change} finish={finish} />}
      {group === "spectrogram" && (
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
              ...(group === "spectrogram" ? { dynamicRange: DYNAMIC_RANGE } : {}),
            }))
          }
        >
          Standard settings
        </button>
      )}
    </details>
  );
}

export function SettingsList({ doc, change = edit, finish = finishGesture, picture = true, medianPitch = null }: {
  doc: Doc;
  change?: Change;
  finish?: () => void;
  /** Include the settings that only affect the picture. */
  picture?: boolean;
  /** Of the recording that these settings are for. */
  medianPitch?: number | null;
}) {
  const speaker = speakerFor(doc.settings.formant.ceiling);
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
      <Field label="Speaker">
        {(id) => (
          <select
            id={id}
            value={speaker ?? ""}
            onChange={(e) => {
              change((d) => withSpeaker(d, e.target.value as Speaker));
            }}
          >
            {!speaker && <option value="" disabled>Other</option>}
            {SPEAKERS.map((x) => (
              <option key={x.id} value={x.id}>{x.label}</option>
            ))}
          </select>
        )}
      </Field>
      {asksForMale(doc, medianPitch) && (
        <div className="suggestion">
          <button type="button" className="link" onClick={() => change((d) => withSpeaker(d, "male"))}>
            Low voice: Adult male ({ceilingOf("male")} Hz)?
          </button>
          <button type="button" className="button bare" aria-label="Keep Adult female" title="Keep Adult female" onClick={() => change((d) => withSpeaker(d, "female"))}>
            <Icon name="close" />
          </button>
        </div>
      )}
      <div id={id} hidden={!open}>
        {open && groups.map((g) => <Group key={g.group} {...g} doc={doc} change={change} finish={finish} />)}
      </div>
    </section>
  );
}
