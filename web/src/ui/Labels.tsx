// The panes for labels, at the top of the panel when they are asked for: search with counts and parts, and symbols.
import { useMemo, useSyncExternalStore } from "react";
import type { AnnotationTier } from "../engine/types";
import { fixed } from "../format";
import {
  currentMatch, goToMatch, insertSymbol, labelledParts, partsFor, queryFor, replaceEverywhere, replaceHere, setQuery, tools, useTools,
} from "../labels/actions";
import { CHART, isCombining } from "../labels/chart";
import { codeOf } from "../labels/codes";
import { changePauses, closePauses, pauses } from "../labels/pauses";
import { type Match, QueryError, counts, find } from "../labels/search";
import { notify } from "../actions";
import { store, useApp, useDoc } from "../store";
import { stem } from "./exports";
import { attempt, save } from "./files";
import { Button, Field, NumberInput } from "./controls";
import { Icon } from "./icons";

function Close({ label, close }: { label: string; close: () => void }) {
  return <button type="button" className="button bare" aria-label={label} title={label} onClick={close}><Icon name="close" /></button>;
}

const MATCHES: Record<Match, string> = { contains: "Part of a label", whole: "Whole label", expression: "Regular expression" };

/** How many labels are listed; more would not be read. */
const LISTED = 200;

function search(tiers: AnnotationTier[], q: Parameters<typeof find>[1]) {
  try {
    return { places: find(tiers, q), counts: counts(tiers, q), parts: partsFor(tiers, q), problem: null };
  } catch (e) {
    if (!(e instanceof QueryError)) throw e;
    return { places: [], counts: [], parts: [], problem: e.message };
  }
}

function SearchPane() {
  const { tiers } = useDoc();
  const { query, replacement } = useTools();
  useApp((s) => s.focus);
  const q = queryFor(tiers, query);
  const { places, counts: list, parts, problem } = useMemo(() => search(tiers, q), [tiers, q.text, q.match, q.tier]);
  const looking = q.text !== "" || q.match === "whole";
  const at = currentMatch(places);
  const close = () => tools.set({ search: false });
  const saveParts = () =>
    attempt(async () => {
      const name = stem(store.get().recording!.name);
      store.set({ busy: "Saving the parts…" });
      try {
        const { bytes, clipped } = await labelledParts(parts, name);
        save(bytes as Uint8Array<ArrayBuffer>, "application/zip", `${name} parts.zip`);
        if (clipped) notify(`${clipped} samples were louder than a WAV file can hold and were clipped.`);
      } finally {
        store.set({ busy: null });
      }
    });
  return (
    <section className="search-pane" aria-label="Labels" onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), close())}>
      <div className="heading"><h3>Labels</h3><Close label="Close labels" close={close} /></div>
      <Field label="Tier">
        {(id) => (
          <select id={id} value={q.tier ?? ""} onChange={(e) => setQuery({ tier: e.target.value === "" ? null : Number(e.target.value) })}>
            <option value="">All tiers</option>
            {tiers.map((t, i) => <option key={i} value={i}>{t.name || `Tier ${i + 1}`}</option>)}
          </select>
        )}
      </Field>
      <Field label="Match">
        {(id) => (
          <select id={id} value={q.match} onChange={(e) => setQuery({ match: e.target.value as Match })}>
            {Object.entries(MATCHES).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        )}
      </Field>
      <div className="search-row">
        <input type="search" aria-label="Find" placeholder="Find" value={q.text} autoComplete="off" spellCheck={false} aria-invalid={problem !== null}
          onChange={(e) => setQuery({ text: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && goToMatch(e.shiftKey ? -1 : 1)} />
        <Button icon="up" label="Previous match" bare disabled={!places.length} onClick={() => goToMatch(-1)} />
        <Button icon="down" label="Next match" bare disabled={!places.length} onClick={() => goToMatch(1)} />
      </div>
      <p className={problem ? "problem" : "hint"} role="status">
        {problem ?? (!looking ? `${list.length} different labels` : places.length ? `${at >= 0 ? `${at + 1} of ` : ""}${places.length} found` : "Not found")}
      </p>
      <div className="search-row">
        <input type="text" aria-label="Replace with" placeholder="Replace with" value={replacement} autoComplete="off" spellCheck={false}
          onChange={(e) => tools.set({ replacement: e.target.value })} />
      </div>
      <div className="point-buttons">
        <Button label="Replace" disabled={!places.length} onClick={replaceHere} />
        <Button label="Replace all" disabled={!places.length} onClick={replaceEverywhere} />
      </div>
      <div className="label-counts">
        <table className="values columns">
          <thead><tr><th scope="col">Label</th><th scope="col">n</th><th scope="col"><abbr title="Mean duration of the intervals">ms</abbr></th></tr></thead>
          <tbody>
            {list.slice(0, LISTED).map((c) => (
              <tr key={c.text}>
                <th scope="row">
                  <button type="button" className="link" onClick={() => { setQuery({ text: c.text, match: "whole" }); goToMatch(1); }}>{c.text || "(empty)"}</button>
                </th>
                <td>{c.count}</td>
                <td>{c.duration ? fixed((1000 * c.duration) / c.count, 0) : ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {list.length > LISTED && <p className="hint">The {LISTED} most frequent of {list.length}.</p>}
      </div>
      <Button label={parts.length === 1 ? "Save 1 part as WAV and TextGrid" : `Save ${parts.length} parts as WAV and TextGrid`} disabled={!parts.length} onClick={saveParts} />
    </section>
  );
}

function PausePane() {
  const { method, silences, speech, found } = useSyncExternalStore(pauses.subscribe, pauses.get);
  const defaults = useApp((s) => s.defaults);
  if (!defaults) return null;
  const silence = silences ?? defaults.silences;
  const activity = speech ?? defaults.speechActivity;
  const loudness = method === "loudness";
  const number = (label: string, unit: string, value: number | null, set: (v: number) => PauseChange, more: { min?: number; positive?: boolean; empty?: string } = {}) => (
    <Field key={label} label={label} unit={unit}>
      {(id) => <NumberInput id={id} value={value} {...more} onChange={(v) => changePauses(set(v as number))} />}
    </Field>
  );
  const text = (label: string, value: string, set: (v: string) => PauseChange) => (
    <Field key={label} label={label}>
      {(id) => <input id={id} type="text" className="label-text" value={value} autoComplete="off" spellCheck={false} onChange={(e) => changePauses(set(e.target.value))} />}
    </Field>
  );
  const s = (patch: Partial<typeof silence>): PauseChange => ({ silences: { ...silence, ...patch } });
  const a = (patch: Partial<typeof activity>): PauseChange => ({ speech: { ...activity, ...patch } });
  const quiet = loudness ? silence.silentLabel : activity.nonSpeechLabel;
  const silent = found?.intervals.filter((v) => v.text === quiet) ?? [];
  return (
    <section className="pauses" aria-label="Pauses">
      <div className="heading"><h3>Pauses</h3><Close label="Close pauses" close={closePauses} /></div>
      <Field label="Find">
        {(id) => (
          <select id={id} value={method} onChange={(e) => changePauses({ method: e.target.value as typeof method })}>
            <option value="loudness">By loudness</option>
            <option value="noise">Speech in noise</option>
          </select>
        )}
      </Field>
      {loudness ? (
        <>
          {number("Threshold", "dB", silence.threshold, (v) => s({ threshold: -Math.abs(v) }))}
          {number("Shortest pause", "s", silence.shortestSilence, (v) => s({ shortestSilence: v }), { min: 0 })}
          {number("Shortest sound", "s", silence.shortestSounding, (v) => s({ shortestSounding: v }), { min: 0 })}
          {text("Label of pauses", silence.silentLabel, (v) => s({ silentLabel: v }))}
          {text("Label of the rest", silence.soundingLabel, (v) => s({ soundingLabel: v }))}
          {number("Pitch floor", "Hz", silence.pitchFloor, (v) => s({ pitchFloor: v }), { positive: true })}
        </>
      ) : (
        <>
          {number("Flatness threshold", "", activity.flatnessThreshold, (v) => a({ flatnessThreshold: v }))}
          {number("Loudness threshold", "dB", activity.silenceThreshold, (v) => a({ silenceThreshold: -Math.abs(v) }))}
          {number("Shortest pause", "s", activity.shortestNonSpeech, (v) => a({ shortestNonSpeech: v }), { min: 0 })}
          {number("Shortest speech", "s", activity.shortestSpeech, (v) => a({ shortestSpeech: v }), { min: 0 })}
          {text("Label of pauses", activity.nonSpeechLabel, (v) => a({ nonSpeechLabel: v }))}
          {text("Label of speech", activity.speechLabel, (v) => a({ speechLabel: v }))}
          {number("From", "Hz", activity.minFrequency, (v) => a({ minFrequency: v }), { min: 0 })}
          {number("To", "Hz", activity.maxFrequency, (v) => a({ maxFrequency: v }), { positive: true })}
        </>
      )}
      <p className="hint" role="status">
        {!found ? "Listening…" : `${silent.length === 1 ? "1 pause" : `${silent.length} pauses`}, ${fixed(silent.reduce((sum, v) => sum + v.end - v.start, 0), 2)} s together`}
      </p>
      {found?.loudnessRange != null && found.loudnessRange < 10 && (
        <p className="hint">The loudest and the softest moment are only {fixed(found.loudnessRange, 0)} dB apart: there may be no pauses, or too much noise.</p>
      )}
    </section>
  );
}
type PauseChange = Parameters<typeof changePauses>[0];

function SymbolChart() {
  return (
    <section className="symbols" aria-label="Phonetic symbols">
      <div className="heading"><h3>Phonetic symbols</h3><Close label="Close phonetic symbols" close={() => tools.set({ symbols: false })} /></div>
      {CHART.map(({ heading, rows }) => (
        <div key={heading} role="group" aria-label={heading}>
          {rows.map(({ label, symbols }) => (
            <div key={label} className="symbol-row">
              <span className="hint">{label}</span>
              <div>
                {symbols.map(([symbol, name]) => {
                  const code = codeOf(symbol);
                  return (
                    <button key={symbol} type="button" aria-label={name} title={`${name}${code ? `, ${code}` : ""}`} onClick={() => insertSymbol(symbol)}>
                      {isCombining(symbol) ? `◌${symbol}` : symbol}
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      ))}
    </section>
  );
}

export function LabelPanes() {
  const { search, symbols, pauses: finding } = useTools();
  const some = useDoc().tiers.length > 0;
  if (!finding && (!some || (!search && !symbols))) return null;
  return (
    <div className="label-panes">
      {finding && <PausePane />}
      {some && symbols && <SymbolChart />}
      {some && search && <SearchPane />}
    </div>
  );
}
