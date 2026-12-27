// The Vowels mode: the plane to see and hear vowels in, the table beside it, and the synthetic vowel.
import { type KeyboardEvent, type PointerEvent, type ReactNode, useCallback, useMemo, useRef, useState } from "react";
import { edit, stopPlaying } from "../actions";
import { changeSettings, useBatch } from "../batch";
import { type Draw, Canvas, combined, useSize } from "../draw/canvas";
import { type Picture, drawCrosshair, drawFrame, drawPath, drawPlane } from "../draw/plane";
import { useTheme } from "../draw/theme";
import { engine } from "../engine-instance";
import type { FrequencyScale, VowelPart, VowelPlace } from "../engine/types";
import { meansCsv, tokensCsv } from "../export/vowels";
import { fixed } from "../format";
import { store, useApp } from "../store";
import { vowelsAmong } from "../vowels/labels";
import { Plane, limitsAround, nearest } from "../vowels/plane";
import { PUBLISHED } from "../vowels/published";
import {
  MIN_GROUP, type Source, type Token, analyzeSynthetic, changePath, choose, openToken, pathDuration, playLast, playPath, playToken, publishedNow, setDuration,
  shownTokens, situation, synthetic, ticked, useShown, useSituation, useVowels, vowels,
} from "../vowels/state";
import { Button, Field, type MenuGroup, NumberInput } from "./controls";
import { attempt, save } from "./files";
import { SpeakerSelect } from "./Settings";

const SCALES: [FrequencyScale, string][] = [["hertz", "Hertz"], ["bark", "Bark"], ["mel", "Mel"], ["erb", "ERB"], ["logarithmic", "Logarithmic"]];
const SIZES: [number, string][] = [[0, "None"], [1, "1 SD"], [1.5, "1.5 SD"], [2, "2 SD"], [2.5, "2.5 SD"]];
const milliseconds = (s: number) => fixed(s * 1000, 0);
const place = ({ f1, f2 }: { f1: number; f2: number }) => `F1 ${fixed(f1, 0)}, F2 ${fixed(f2, 0)} Hz`;
const describe = (t: Token) =>
  `${t.text}, ${t.from.name}, ${fixed(t.start, 2)}–${fixed(t.end, 2)} s, ${milliseconds(t.end - t.start)} ms: ${place({ f1: t.formants[0]!, f2: t.formants[1]! })}`;

// ---- Choices

export function SourceSelect() {
  const { source, sources } = useSituation();
  const recording = useApp((s) => s.recording);
  const files = useBatch((s) => s.files.filter((f) => f.grid).length);
  const title = useVowels((s) => s.sample?.title);
  const names: Record<Source, string> = {
    recording: recording?.name ?? "",
    batch: `Batch, ${files} file${files === 1 ? "" : "s"}`,
    sample: `Sample: ${(title ?? "two women").replace(/^Vowels of |, for Batch$/g, "")}`,
  };
  return (
    <select className="source" aria-label="Vowels of" value={source} onChange={(e) => vowels.set({ source: e.target.value as Source, tier: null, chosen: null, ticks: {} })}>
      {sources.map((s) => <option key={s} value={s}>{names[s]}</option>)}
    </select>
  );
}

function PublishedSelect({ id }: { id?: string }) {
  const now = useSituation();
  const tokens = useVowels((s) => s.tokens);
  const choice = useVowels((s) => s.published);
  return (
    <select id={id} value={publishedNow(now, tokens, choice)} onChange={(e) => vowels.set({ published: e.target.value })}>
      <option value="none">None</option>
      {["American English", "Dutch"].map((language) => (
        <optgroup key={language} label={language}>
          {PUBLISHED.filter((t) => t.language === language).flatMap((t) =>
            t.groups.map((g) => <option key={t.id + g} value={`${t.id}/${g}`}>{language}, {g} ({t.name.replace(/ (&|et al\.).*(?= \d)/, "")})</option>))}
        </optgroup>
      ))}
    </select>
  );
}

type Choice = { label: string; control: (id: string) => ReactNode };
const TIER: Choice = {
  label: "Tier",
  control: (id) => <TierSelect id={id} />,
};
const LOOKS: Choice[] = [
  { label: "Scale", control: (id) => <ScaleSelect id={id} /> },
  { label: "Ellipses", control: (id) => <SizeSelect id={id} /> },
  { label: "Published", control: (id) => <PublishedSelect id={id} /> },
];

function TierSelect({ id }: { id: string }) {
  const { tiers, tier } = useSituation();
  return (
    <select id={id} value={tier ?? ""} disabled={!tiers.length} onChange={(e) => vowels.set({ tier: e.target.value, chosen: null, ticks: {} })}>
      {tier === null && <option value="">{tiers.length ? "Choose" : "None"}</option>}
      {tiers.map((t) => <option key={t}>{t}</option>)}
    </select>
  );
}
function ScaleSelect({ id }: { id: string }) {
  const scale = useVowels((s) => s.scale);
  return (
    <select id={id} value={scale} onChange={(e) => vowels.set({ scale: e.target.value as FrequencyScale })}>
      {SCALES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
    </select>
  );
}
function SizeSelect({ id }: { id: string }) {
  const sigmas = useVowels((s) => s.sigmas);
  return (
    <select id={id} value={sigmas} onChange={(e) => vowels.set({ sigmas: Number(e.target.value) })}>
      {SIZES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
    </select>
  );
}

const PLAY = ["Play vowel", "Play glide", "Play token"];

export function VowelBar({ narrow, small }: { narrow: boolean; small: boolean }) {
  const playing = useApp((s) => s.playing !== null);
  const label = useVowels((s) => (s.last === "token" && s.chosen?.token ? PLAY[2]! : s.path.length > 1 ? PLAY[1]! : PLAY[0]!));
  const ready = useVowels((s) => s.path.length > 0 || !!s.chosen?.token);
  return (
    <div className="bar vowel-bar" role="toolbar" aria-label="Vowels">
      <Button icon={playing ? "stop" : "play"} label={playing ? "Stop" : label} alternative={[...PLAY, "Stop"]} keys="Space" bare={small} primary disabled={!ready && !playing} onClick={() => (playing ? stopPlaying() : playLast())} />
      {(narrow ? [TIER] : [TIER, ...LOOKS]).map(({ label: name, control }) => {
        const id = `vowels-${name.replace(" ", "-")}`;
        return <span key={name} className="choice"><label htmlFor={id}>{name}</label>{control(id)}</span>;
      })}
    </div>
  );
}

// ---- The plane

/** From this many pixels on, a press is a drawing. */
const DRAWN = 5;

interface Hover {
  token: number;
  f1: number;
  f2: number;
}

export function VowelPlane() {
  const area = useRef<HTMLDivElement>(null);
  const size = useSize(area);
  const theme = useTheme();
  const { source, tier } = useSituation();
  const defaults = useApp((s) => s.defaults);
  const s = useVowels((v) => v);
  const shown = useShown();
  const [hover, setHover] = useState<Hover | null>(null);
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const [drawing, setDrawing] = useState<[number, number][] | null>(null);
  const gesture = useRef<{ x: number; y: number; id: number; places: { x: number; y: number; time: number }[]; drawn: boolean } | null>(null);

  const font = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.78;
  const plane = useMemo(() => {
    if (!size || !s.ruler || !defaults) return null;
    const [left, top, right, bottom] = [Math.round(font * 3.1), Math.round(font * 0.7), Math.round(font * 0.8), Math.round(font * 1.8)];
    const box = { left, top, width: Math.max(10, size.width - left - right), height: Math.max(10, size.height - top - bottom) };
    const { f1Minimum, f1Maximum, f2Minimum, f2Maximum } = defaults.vowelLimits;
    // Vowels that are unticked count too, so that the axes stand still when they are ticked again.
    const among = vowelsAmong(s.tokens.map((t) => t.text));
    const own = s.tokens.flatMap((t) =>
      (among.has(t.label) || s.ticks[t.label]) && t.formants[0] != null && t.formants[1] != null ? [{ f1: t.formants[0], f2: t.formants[1] }] : []);
    const places = own.length ? [...own, ...s.marks.map((m) => ({ f1: m.group.f1, f2: m.group.f2 }))] : [];
    return new Plane(box, limitsAround(places, { f1: [f1Minimum, f1Maximum], f2: [f2Minimum, f2Maximum] }), s.ruler);
  }, [size, s.ruler, s.tokens, s.ticks, s.marks, defaults, font]);

  const picture = useMemo((): Picture => ({
    tokens: shown.map((t) => ({ label: t.label, f1: t.formants[0]!, f2: t.formants[1]! })),
    groups: s.groups.filter((g) => g.count >= MIN_GROUP),
    ellipses: s.sigmas > 0,
    published: s.marks,
    chosen: s.chosen?.label ?? null,
    token: shown.findIndex((t) => t.id === s.chosen?.token),
    path: s.path,
    selection: s.chosen?.token ? null : s.selection,
  }), [shown, s.groups, s.sigmas, s.marks, s.chosen, s.path, s.selection]);

  const draw = useCallback<Draw>((g) => {
    if (!plane) return;
    drawFrame(g, plane, font, theme, s.scale);
    drawPlane(g, plane, picture, font, theme);
  }, [plane, picture, font, theme, s.scale]);
  const over = useCallback<Draw>((g) => {
    if (!plane) return;
    drawPath(g, drawing ?? s.path.map((p) => plane.at(p.f1, p.f2)), theme);
    if (at) drawCrosshair(g, at.x, at.y, theme);
  }, [plane, drawing, s.path, at, theme]);

  const places = useMemo(() => (plane ? shown.map((t) => plane.at(t.formants[0]!, t.formants[1]!)) : []), [plane, shown]);
  const inside = (x: number, y: number) => {
    const b = plane!.box;
    return { x: Math.min(Math.max(x, b.left), b.left + b.width), y: Math.min(Math.max(y, b.top), b.top + b.height) };
  };
  const find = (x: number, y: number, touch: boolean) => nearest(places, x, y, touch ? 18 : 9);
  const press = (x: number, y: number, touch: boolean, extend = false) => {
    const i = find(x, y, touch);
    const hz = plane!.hertz(x, y);
    if (extend && s.path.length) void changePath({ extend: { ...hz, seconds: 0.1 } });
    else if (i >= 0) void playToken(shown[i]!);
    else void playPath([{ time: 0, ...hz }]);
  };
  const point = (e: PointerEvent) => {
    const r = area.current!.getBoundingClientRect();
    return { ...inside(e.clientX - r.left, e.clientY - r.top), time: e.timeStamp / 1000 };
  };

  const onPointerDown = (e: PointerEvent) => {
    if (!plane || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const p = point(e);
    setAt(null);
    if (!e.shiftKey) gesture.current = { ...p, id: e.pointerId, places: [p], drawn: false };
    press(p.x, p.y, e.pointerType === "touch", e.shiftKey);
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!plane) return;
    const p = point(e);
    const g = gesture.current;
    if (!g) {
      if (e.pointerType !== "touch") setHover({ token: find(p.x, p.y, false), ...plane.hertz(p.x, p.y) });
      return;
    }
    if (g.id !== e.pointerId) return;
    if (!g.drawn && Math.hypot(p.x - g.x, p.y - g.y) < DRAWN) return;
    if (!g.drawn) stopPlaying();
    g.drawn = true;
    // The glide keeps the timing of the hand.
    if (p.time > g.places.at(-1)!.time + 0.001) g.places.push(p);
    setDrawing(g.places.map((q) => [q.x, q.y]));
  };
  const onPointerUp = (e: PointerEvent) => {
    const g = gesture.current;
    if (!g || g.id !== e.pointerId) return;
    gesture.current = null;
    setDrawing(null);
    if (!g.drawn || g.places.length < 2 || e.type === "pointercancel") return;
    const start = g.places[0]!.time;
    void playPath(g.places.map((p): VowelPlace => ({ time: p.time - start, ...plane!.hertz(p.x, p.y) })));
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (!plane || e.ctrlKey || e.metaKey) return;
    const step = e.altKey ? 1 : 10;
    const by = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    const b = plane.box;
    const from = at ?? { x: b.left + b.width / 2, y: b.top + b.height / 2 };
    if (by) {
      const next = inside(from.x + by[0]!, from.y + by[1]!);
      setAt(next);
      setHover({ token: find(next.x, next.y, false), ...plane.hertz(next.x, next.y) });
    } else if (e.key === " " && at) press(at.x, at.y, false, e.shiftKey);
    else if (e.key === "Enter" && at && find(at.x, at.y, false) >= 0) void openToken(shown[find(at.x, at.y, false)]!);
    else if (e.key === "Escape") {
      setAt(null);
      choose(null);
      return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const chosen = shown.find((t) => t.id === s.chosen?.token);
  const under = hover && hover.token >= 0 ? shown[hover.token] : undefined;
  const line = under ? describe(under)
    : hover ? `${place(hover)}. Press to hear this vowel, draw to hear a glide.`
      : chosen ? describe(chosen)
        : s.path.length > 1 ? `Glide from ${place(s.path[0]!)} to ${place(s.path.at(-1)!)}`
          : s.path[0] ? place(s.path[0])
            : "Press in the plane to hear a vowel, draw to hear a glide.";
  const none = source === "recording" && !s.tokens.length && !s.progress;
  return (
    <>
      {none && (
        <p className="vowel-note">
          {tier === null ? "This recording has no labelled vowels. Label a tier in Analyze, or see the " : "This tier has no labels. Choose another, or see the "}
          <button type="button" className="link" onClick={() => vowels.set({ source: "sample" })}>vowels of the sample</button>.
        </p>
      )}
      {s.problem && <p className="vowel-note problem" role="alert">{s.problem}</p>}
      <div
        ref={area}
        className="vowel-plane"
        tabIndex={0}
        role="application"
        aria-roledescription="vowel plane"
        aria-label="F1 downwards, F2 to the left. Arrow keys move, Space plays what is there, Enter opens a vowel in its recording. The table has the same vowels."
        aria-describedby="vowel-line"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onPointerLeave={() => !gesture.current && setHover(null)}
        onDoubleClick={(e) => {
          const r = area.current!.getBoundingClientRect();
          const i = find(e.clientX - r.left, e.clientY - r.top, false);
          if (i >= 0) void openToken(shown[i]!);
        }}
        onKeyDown={onKeyDown}
      >
        <Canvas draw={draw} over={over} className="plane-track" />
      </div>
      <div className="vowel-line">
        <span id="vowel-line" aria-live="polite">{s.progress ? `Measuring, ${s.progress.done} of ${s.progress.total} files` : line}</span>
        {chosen && <Button label="Open in Analyze" onClick={() => void openToken(chosen)} />}
      </div>
    </>
  );
}

// ---- The panel

function VowelTable() {
  const s = useVowels((v) => v);
  const shown = useShown();
  const all = useMemo(() => {
    const among = vowelsAmong(s.tokens.map((t) => t.text));
    const labels = [...new Set(s.tokens.map((t) => t.label))].sort();
    const row = (label: string) => ({ label, on: ticked(s, among, label), vowel: among.has(label) });
    const rows = labels.map(row);
    return { vowels: rows.filter((r) => r.vowel || r.on), others: rows.filter((r) => !r.vowel && !r.on) };
  }, [s.tokens, s.ticks]);
  const short = s.tokens.filter((t) => t.end - t.start < s.shortest - 1e-9).length;
  if (!s.tokens.length) return null;

  const row = ({ label, on }: { label: string; on: boolean }) => {
    const group = s.groups.find((g) => g.label === label);
    const own = shown.filter((t) => t.label === label);
    const chosen = s.chosen?.label === label;
    const count = on ? own.length : s.tokens.filter((t) => t.label === label).length;
    return [
      <tr key={label} className={chosen ? "chosen" : undefined}>
        <th scope="row">
          <input type="checkbox" aria-label={`Show ${label}`} checked={on} onChange={() => vowels.set({ ticks: { ...s.ticks, [label]: !on } })} />
          <button type="button" aria-expanded={chosen} disabled={!own.length} onClick={() => choose(chosen ? null : label)}>{label}</button>
        </th>
        <td>{count}</td>
        <td>{on && group ? fixed(group.f1, 0) : ""}</td>
        <td>{on && group ? fixed(group.f2, 0) : ""}</td>
        <td>{on && own.length ? milliseconds(own.reduce((sum, t) => sum + t.end - t.start, 0) / own.length) : ""}</td>
      </tr>,
      ...(chosen
        ? own.map((t) => (
          <tr key={t.id} className={`token${s.chosen?.token === t.id ? " chosen" : ""}`}>
            <th scope="row" colSpan={2}>
              <button type="button" title={`${t.from.name}: play; double-click opens it in Analyze`} aria-label={`Play ${describe(t)}`} onClick={() => void playToken(t)} onDoubleClick={() => void openToken(t)}>
                {new Set(own.map((o) => o.from.key)).size > 1 ? `${t.from.name.replace(/\.[^.]+$/, "")} ` : ""}{fixed(t.start, 2)} s
              </button>
            </th>
            <td>{fixed(t.formants[0], 0)}</td>
            <td>{fixed(t.formants[1], 0)}</td>
            <td>{milliseconds(t.end - t.start)}</td>
          </tr>
        ))
        : []),
    ];
  };
  return (
    <section>
      <table className="vowel-table">
        <thead>
          <tr><th scope="col">Vowel</th><th scope="col">n</th><th scope="col">F1 <span className="unit">Hz</span></th><th scope="col">F2 <span className="unit">Hz</span></th><th scope="col">ms</th></tr>
        </thead>
        <tbody>{all.vowels.flatMap(row)}</tbody>
      </table>
      {short > 0 && <p className="hint">{short} shorter than {milliseconds(s.shortest)} ms left out.</p>}
      {all.others.length > 0 && (
        <details className="group">
          <summary>Other labels <span className="detail">{all.others.length}</span></summary>
          <table className="vowel-table"><tbody>{all.others.flatMap(row)}</tbody></table>
        </details>
      )}
    </section>
  );
}

function Synthetic() {
  const path = useVowels((s) => s.path);
  const steady = useVowels((s) => s.duration);
  const own = useVowels((s) => s.sound);
  const standard = useApp((s) => s.defaults?.vowelSound);
  const sound = own ?? standard;
  if (!sound) return null;
  return (
    <section>
      <div className="heading"><h3>Synthetic vowel</h3></div>
      <Field label="Pitch" unit="Hz">
        {(id) => <NumberInput id={id} value={sound.pitch} min={20} max={2000} onChange={(pitch) => {
          vowels.set({ sound: { ...sound, pitch: pitch! } });
          void playPath(vowels.get().path);
        }} />}
      </Field>
      <Field label="Duration" unit="s">
        {(id) => <NumberInput id={id} value={pathDuration(path, steady)} digits={2} min={0.02} max={10} onChange={(v) => setDuration(v!)} />}
      </Field>
      <div className="point-buttons">
        <Button label="Reverse" disabled={path.length < 2} onClick={() => void changePath("reverse")} />
        <Button label="Save WAV" disabled={!path.length} onClick={saveSynthetic} />
        <Button label="Analyze" name="Analyze the synthetic vowel" disabled={!path.length} onClick={() => void analyzeSynthetic()} />
      </div>
    </section>
  );
}

/** Which formants, and how the plane and the synthetic vowel are made. */
function VowelSettings({ narrow }: { narrow: boolean }) {
  const open = useApp((s) => s.settingsOpen);
  const { source } = useSituation();
  const doc = useApp((s) => s.history?.present);
  const batchDoc = useBatch((s) => s.doc);
  const part = useVowels((s) => s.part);
  const shortest = useVowels((s) => s.shortest);
  const tokens = useVowels((s) => s.tokens);
  const choice = useVowels((s) => s.published);
  const own = useVowels((s) => s.sound);
  const standard = useApp((s) => s.defaults?.vowelSound);
  const sound = own ?? standard;
  const now = useSituation();
  const table = PUBLISHED.find((t) => publishedNow(now, tokens, choice).startsWith(`${t.id}/`));
  const set = (patch: Partial<NonNullable<typeof sound>>) => vowels.set({ sound: { ...sound!, ...patch } });
  const higher = (i: number, patch: { frequency?: number; bandwidth?: number }) => set({ higher: sound!.higher.map((h, k) => (k === i ? { ...h, ...patch } : h)) });
  return (
    <section className="settings" aria-label="Settings">
      <h2><button type="button" className="more" aria-expanded={open} onClick={() => store.set({ settingsOpen: !open })}>Settings</button></h2>
      {open && (
        <>
          {narrow && LOOKS.map(({ label, control }) => <Field key={label} label={label}>{control}</Field>)}
          {source === "recording" && doc && <Field label="Speaker">{(id) => <SpeakerSelect id={id} doc={doc} change={edit} />}</Field>}
          {source === "batch" && batchDoc && <Field label="Speaker">{(id) => <SpeakerSelect id={id} doc={batchDoc} change={changeSettings} />}</Field>}
          <Field label="Formants">
            {(id) => (
              <select id={id} value={part} onChange={(e) => vowels.set({ part: e.target.value as VowelPart })}>
                <option value="middleHalf">Median, middle half</option>
                <option value="middle">At the middle</option>
              </select>
            )}
          </Field>
          <Field label="Shortest vowel" unit="ms">
            {(id) => <NumberInput id={id} value={shortest * 1000} min={0} onChange={(v) => vowels.set({ shortest: v! / 1000 })} />}
          </Field>
          {table && (
            <details className="group">
              <summary>Published vowels</summary>
              <p>{table.name}: {table.description}.</p>
              <p className="hint">{table.source}</p>
            </details>
          )}
          {sound && (
            <details className="group">
              <summary>Synthetic vowel</summary>
              <Field label="Pitch slope, octaves per second">{(id) => <NumberInput id={id} value={sound.pitchSlope} onChange={(v) => set({ pitchSlope: v! })} />}</Field>
              <Field label="F1 divided by its bandwidth">{(id) => <NumberInput id={id} value={sound.q1} positive onChange={(v) => set({ q1: v! })} />}</Field>
              <Field label="F2 divided by its bandwidth">{(id) => <NumberInput id={id} value={sound.q2} positive onChange={(v) => set({ q2: v! })} />}</Field>
              {sound.higher.map((h, i) => (
                <div key={i} className="higher">
                  <span>F{i + 3}, bandwidth</span>
                  <NumberInput label={`F${i + 3}`} value={h.frequency} positive onChange={(v) => higher(i, { frequency: v! })} />
                  <NumberInput label={`Bandwidth of F${i + 3}`} value={h.bandwidth} positive onChange={(v) => higher(i, { bandwidth: v! })} />
                  <span className="unit">Hz</span>
                </div>
              ))}
              {own && <button type="button" className="link" onClick={() => vowels.set({ sound: null })}>Standard settings</button>}
            </details>
          )}
        </>
      )}
    </section>
  );
}

export function VowelPanel({ narrow }: { narrow: boolean }) {
  return (
    <>
      <div className="measurements">
        <VowelTable />
        <Synthetic />
      </div>
      <VowelSettings narrow={narrow} />
    </>
  );
}

// ---- Export

const saveSynthetic = () =>
  attempt(async () => {
    const { info, name } = await synthetic();
    try {
      const { bytes } = await engine.encodeWav(info.id, 0, info.duration);
      save(bytes as Uint8Array<ArrayBuffer>, "audio/wav", name);
    } finally {
      void engine.close(info.id).catch(() => {});
    }
  });

export function vowelExports(): MenuGroup[] {
  const s = vowels.get();
  const shown = shownTokens(s.tokens, s.ticks, s.shortest);
  const { source, files } = situation();
  const stem = source === "recording" && files[0] ? files[0].name.replace(/\.[^.]+$/, "") : "vowels";
  const table = (label: string, make: () => string, name: string, on: boolean) => ({
    label, disabled: !on, onSelect: () => attempt(() => save(make(), "text/csv;charset=utf-8", `${stem} ${name}.csv`)),
  });
  return [{
    items: [
      table("Vowels (CSV)", () => tokensCsv(shown), "vowels", shown.length > 0),
      table("Means (CSV)", () => meansCsv(s.groups, s.scale), "vowel means", s.groups.length > 0),
      { label: "Picture (PNG)", onSelect: () => attempt(async () => {
        const style = getComputedStyle(document.documentElement);
        const canvases = document.querySelectorAll<HTMLCanvasElement>(".vowel-plane canvas");
        const image = combined(canvases, style.getPropertyValue("--bg"), style.getPropertyValue("--ink"), "", Math.max(2, devicePixelRatio));
        const blob = await new Promise<Blob | null>((done) => image.toBlob(done, "image/png"));
        if (!blob) throw new Error("The browser could not make the picture.");
        save(blob, "image/png", `${stem} vowel plane.png`);
      }) },
      { label: "Synthetic vowel (WAV)", disabled: !s.path.length, onSelect: saveSynthetic },
    ],
  }];
}
