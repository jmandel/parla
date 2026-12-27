// The panel of Edit, Sound: steps on the selection, on everything, and with other recordings.
import { type ReactNode, useState, useSyncExternalStore } from "react";
import type { EditDefaults, EditStep, FilterScale, NoiseSettings, SoundFilter } from "../engine/types";
import type { Doc } from "../doc/doc";
import {
  copy, cut, editor, filterPart, insertSilence, onEverything, onPart, onSelection, paste, removeSelection, withFile,
} from "../sound/edit";
import { inWords } from "../sound/words";
import { useApp, useDoc } from "../store";
import type { Range } from "../view/timeline";
import { Button, Field, NumberInput, Operation } from "./controls";
import { TimeRange } from "./Measurements";
import { AUDIO, pick } from "./files";

const useEditor = () => useSyncExternalStore(editor.subscribe, editor.get);
const useSelected = (): Range | null => {
  const r = useApp((s) => s.selection);
  return r && r.to > r.from ? r : null;
};

/** The source of a step, if it is a file. */
const fileName = (d: Doc) => (source: string) => d.sources[source]?.name ?? null;

const FILTERS: Record<SoundFilter["kind"] | "noise", string> = {
  passBand: "Pass a band",
  stopBand: "Stop a band",
  oneFormant: "One formant",
  preEmphasis: "Pre-emphasis",
  deEmphasis: "De-emphasis",
  noise: "Reduce noise",
};
const SCALES: Record<FilterScale, string> = { none: "As it comes", peak: "Peak at 0.99", intensity: "As loud as before" };
/** What Praat does after each filter. */
const scaleFor = (kind: SoundFilter["kind"]): FilterScale => (kind === "passBand" || kind === "stopBand" ? "none" : "peak");

const Group = ({ label, children }: { label: string; children: ReactNode }) => (
  <details className="group">
    <summary>{label}</summary>
    {children}
  </details>
);

const Num = ({ label, unit, value, set, min, positive }: { label: string; unit?: string; value: number; set: (v: number) => void; min?: number; positive?: boolean }) => (
  <Field label={label} unit={unit}>{(id) => <NumberInput id={id} value={value} min={min} positive={positive} onChange={(v) => set(v!)} />}</Field>
);

function Filter({ defaults, selected }: { defaults: EditDefaults; selected: Range | null }) {
  const [kind, setKind] = useState<keyof typeof FILTERS>("passBand");
  const [band, setBand] = useState(defaults.passBand);
  const [formant, setFormant] = useState(defaults.oneFormant);
  const [from, setFrom] = useState(defaults.emphasisFrom);
  const [noise, setNoise] = useState<NoiseSettings>(defaults.noise);
  const [scale, setScale] = useState<FilterScale>("none");
  const choose = (k: keyof typeof FILTERS) => {
    setKind(k);
    if (k !== "noise") setScale(scaleFor(k));
  };
  const apply = () => {
    if (kind === "noise") return onPart((r) => ({ kind: "reduceNoise", ...r, settings: noise }));
    const filter: SoundFilter =
      kind === "passBand" || kind === "stopBand" ? { kind, ...band } : kind === "oneFormant" ? { kind, ...formant } : { kind, from };
    filterPart(filter, scale);
  };
  const sampled = noise.noise.to > noise.noise.from;
  return (
    <Group label={selected ? "Filter the selection" : "Filter everything"}>
      <Field label="Type">
        {(id) => (
          <select id={id} value={kind} onChange={(e) => choose(e.target.value as keyof typeof FILTERS)}>
            {Object.entries(FILTERS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </select>
        )}
      </Field>
      {(kind === "passBand" || kind === "stopBand") && (
        <>
          <Num label="From" unit="Hz" value={band.from} min={0} set={(v) => setBand({ ...band, from: v })} />
          <Num label="To" unit="Hz" value={band.to} min={0} set={(v) => setBand({ ...band, to: v })} />
          <Num label="Smoothing" unit="Hz" value={band.smoothing} positive set={(v) => setBand({ ...band, smoothing: v })} />
        </>
      )}
      {kind === "oneFormant" && (
        <>
          <Num label="Frequency" unit="Hz" value={formant.frequency} positive set={(v) => setFormant({ ...formant, frequency: v })} />
          <Num label="Bandwidth" unit="Hz" value={formant.bandwidth} positive set={(v) => setFormant({ ...formant, bandwidth: v })} />
        </>
      )}
      {(kind === "preEmphasis" || kind === "deEmphasis") && <Num label="From" unit="Hz" value={from} min={0} set={setFrom} />}
      {kind === "noise" ? (
        <>
          <Num label="Noise reduction" unit="dB" value={noise.dB} set={(v) => setNoise({ ...noise, dB: -Math.abs(v) })} />
          <Field label="Noise alone">
            {(id) => (
              <select id={id} value={sampled ? "selection" : "softest"} onChange={(e) => setNoise({ ...noise, noise: e.target.value === "selection" && selected ? { ...selected } : { from: 0, to: 0 } })}>
                <option value="softest">In the softest moment</option>
                <option value="selection" disabled={!selected && !sampled}>{sampled ? `In ${noise.noise.from.toFixed(2)}–${noise.noise.to.toFixed(2)} s` : "In the selection of now"}</option>
              </select>
            )}
          </Field>
        </>
      ) : (
        <Field label="Level">
          {(id) => (
            <select id={id} value={scale} onChange={(e) => setScale(e.target.value as FilterScale)}>
              {Object.entries(SCALES).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
            </select>
          )}
        </Field>
      )}
      <div className="moves"><Button label={kind === "noise" ? "Reduce noise" : "Filter"} onClick={apply} /></div>
    </Group>
  );
}

function Everything({ defaults, channels, sampleRate }: { defaults: EditDefaults; channels: number; sampleRate: number }) {
  return (
    <Group label="The whole recording">
      <Operation unit="" initial={defaults.peak} min={0} max={1} action="Scale peak" apply={(peak) => onEverything({ kind: "scalePeak", peak })} />
      <Operation unit="dB" initial={defaults.intensity} min={0} action="Scale intensity" apply={(dB) => onEverything({ kind: "scaleIntensity", dB })} />
      <Operation unit="Hz" initial={sampleRate} min={1000} action="Resample" apply={(rate) => onEverything({ kind: "resample", sampleRate: rate, precision: defaults.resamplePrecision })} />
      {channels === 1 && (
        <Operation unit="×" initial={defaults.lengthen.factor} min={0.1} max={3} action="Lengthen" apply={(factor) => onEverything({ kind: "lengthen", ...defaults.lengthen, factor })} />
      )}
      <div className="moves"><Button label="Subtract mean" onClick={() => onEverything({ kind: "subtractMean" })} /></div>
    </Group>
  );
}

function Others({ defaults, channels }: { defaults: EditDefaults; channels: number }) {
  const [overlap, setOverlap] = useState(defaults.overlap);
  const [channel, setChannel] = useState(0);
  const file = (use: Parameters<typeof withFile>[1], needs?: "channels") => pick(AUDIO, false, ([f]) => f && withFile(f, use, needs));
  return (
    <Group label="Other files and channels">
      <div className="moves">
        <Button label="Append…" name="Append a file" onClick={() => file((source) => ({ kind: "append", at: "end", source, overlap }))} />
        <Button label="Put before…" name="Put a file before" onClick={() => file((source) => ({ kind: "append", at: "start", source, overlap }))} />
        <Button label="Insert at cursor…" name="Insert a file at the cursor" onClick={() => file((source, s) => (s.selection ? { kind: "paste", ...s.selection, source } : null))} />
      </div>
      <Num label="Overlap" unit="s" value={overlap} min={0} set={setOverlap} />
      {channels > 1 ? (
        <>
          <Field label="Keep channel">
            {(id) => (
              <select id={id} value={channel} onChange={(e) => setChannel(Number(e.target.value))}>
                {Array.from({ length: channels }, (_, i) => <option key={i} value={i}>{i + 1}</option>)}
              </select>
            )}
          </Field>
          <div className="moves">
            <Button label="Keep this channel" onClick={() => onEverything({ kind: "extractChannel", channel })} />
            <Button label="Convert to mono" onClick={() => onEverything({ kind: "mono" })} />
          </div>
        </>
      ) : (
        <div className="moves"><Button label="Add a second channel…" name="Add a second channel from a file" onClick={() => file((source) => ({ kind: "addChannels", source }), "channels")} /></div>
      )}
    </Group>
  );
}

export function SoundPanel() {
  const doc = useDoc();
  const defaults = useApp((s) => s.defaults?.edit);
  const info = useApp((s) => s.recording!.info);
  const cursor = useApp((s) => s.selection !== null);
  const selected = useSelected();
  const { zero, clip } = useEditor();
  if (!defaults) return null;
  const selection = (label: string, step: (r: Range) => EditStep) => <Button key={label} label={label} disabled={!selected} onClick={() => onSelection(step)} />;
  return (
    <div className="measurements">
      <TimeRange />
      <section>
        <div className="heading"><h3>{selected ? "Change the selection" : "Select a part to change it"}</h3></div>
        <div className="moves">
          <Button label="Cut" keys="Ctrl X" disabled={!selected} onClick={cut} />
          <Button label="Copy" keys="Ctrl C" disabled={!selected} onClick={copy} />
          <Button label="Paste" keys="Ctrl V" disabled={!clip} onClick={paste} />
          <Button label="Delete" keys="Delete" disabled={!selected} onClick={removeSelection} />
          {selection("Keep only this", (r) => ({ kind: "keep", ...r }))}
          {selection("Silence", (r) => ({ kind: "silence", ...r }))}
          {selection("Reverse", (r) => ({ kind: "reverse", ...r }))}
          {selection("Fade in", (r) => ({ kind: "fadeIn", ...r }))}
          {selection("Fade out", (r) => ({ kind: "fadeOut", ...r }))}
        </div>
        <Field label="At zero crossings">{(id) => <input id={id} type="checkbox" checked={zero} onChange={(e) => editor.set({ zero: e.target.checked })} />}</Field>
        <Operation unit="dB" initial={6} action="Change level" disabled={!selected} apply={(dB) => onSelection((r) => ({ kind: "level", ...r, dB }))} />
        <Operation unit="s" initial={0.5} min={0} action="Insert silence" disabled={!cursor} apply={insertSilence} />
      </section>
      <Filter defaults={defaults} selected={selected} />
      <Everything key={info.sampleRate} defaults={defaults} channels={info.channels} sampleRate={info.sampleRate} />
      <Others defaults={defaults} channels={info.channels} />
      {doc.sound.length > 0 && (
        <section>
          <div className="heading"><h3>Steps</h3></div>
          <ol className="steps">{doc.sound.map((s, i) => <li key={i}>{inWords(s, fileName(doc))}</li>)}</ol>
          <p className="hint">The opened file stays as it was.</p>
        </section>
      )}
    </div>
  );
}
