// The formants as Audapter finds them, over those of Praat.
import { edit } from "../actions";
import { withSetting } from "../doc/doc";
import type { AudapterSettings } from "../engine/types";
import { percent } from "../format";
import { shareFar } from "../formants-compared";
import { useApp, useDoc } from "../store";
import { Field } from "./controls";

const ORDERS = [9, 10, 11, 12, 13, 14, 15, 16, 17];
const PAST: Record<AudapterSettings["past"], string> = {
  average: "Fading average",
  viterbi: "Viterbi across snapshots",
  nothing: "Not used",
};

function Difference({ from, to }: { from: number; to: number }) {
  const { value, pending } = useApp((s) => s.formants);
  const far = !pending && value?.behind && from < to ? shareFar(value, value.behind, from, to) : null;
  return (
    <p className="hint">
      Lines are Audapter’s formants, and gray dots are Praat’s.
      {far && ` F1 is more than 20 % away from Praat’s in ${percent(far[0], 0)} % of the snapshots, and F2 in ${percent(far[1], 0)} %.`}{" "}
      <a href="./praat-and-audapter.html">How the two differ</a>
    </p>
  );
}

/** An experiment, among the settings; it is never saved with a recording. */
export function AudapterSwitch() {
  const { audapter } = useDoc().settings.formant;
  const standard = useApp((s) => s.defaults?.audapter);
  if (!standard) return null;
  return (
    <Field label="Audapter’s method">
      {(id) => <input id={id} type="checkbox" checked={!!audapter} onChange={(e) => edit((d) => withSetting(d, "formant", { audapter: e.target.checked ? standard : null }))} />}
    </Field>
  );
}

/** What can be changed, and the result, once it is on. */
export function AudapterControls({ from, to }: { from: number; to: number }) {
  const { audapter, ceiling } = useDoc().settings.formant;
  if (!audapter) return null;
  const set = (patch: Partial<AudapterSettings>) =>
    edit((d) => withSetting(d, "formant", { audapter: { ...(d.settings.formant.audapter ?? audapter), ...patch } }));
  // As in the engine.
  const usual = ceiling > 0 && ceiling < 5250 ? 13 : 11;
  return (
    <>
      <Field label="LPC order">
        {(id) => (
          <select id={id} value={audapter.order ?? usual} onChange={(e) => set({ order: Number(e.target.value) === usual ? null : Number(e.target.value) })}>
            {ORDERS.map((n) => <option key={n} value={n}>{n === usual ? `${n}, standard` : n}</option>)}
          </select>
        )}
      </Field>
      <Field label="Earlier snapshots">
        {(id) => (
          <select id={id} value={audapter.past} onChange={(e) => set({ past: e.target.value as AudapterSettings["past"] })}>
            {Object.entries(PAST).map(([k, label]) => <option key={k} value={k}>{label}</option>)}
          </select>
        )}
      </Field>
      <Field label="Cepstral liftering">{(id) => <input id={id} type="checkbox" checked={audapter.liftering} onChange={(e) => set({ liftering: e.target.checked })} />}</Field>
      <Difference from={from} to={to} />
      <button type="button" className="link" onClick={() => edit((d) => withSetting(d, "formant", { audapter: null }))}>Back to Praat’s method</button>
    </>
  );
}
