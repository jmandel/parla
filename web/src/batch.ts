// Measuring many files with the same settings.
import { useSyncExternalStore } from "react";
import { type Doc, moreSettings, newDoc, praatFormants, withSetting, withoutCeilingChoices } from "./doc/doc";
import { fromCodes, mapLabels } from "./labels/codes";
import { engine, messageOf } from "./engine-instance";
import type { TextGrid } from "./engine/types";
import { fitting, measuring } from "./sound/corrections";
import { audioKey } from "./storage";
import type { ColumnGroup, MeasuredPart } from "./export/columns";
import { Store, store } from "./store";

export interface BatchFile {
  id: number;
  file: File;
  grid: TextGrid | null;
  /** Why its TextGrid could not be read. */
  gridProblem?: string;
  /** null while it waits. */
  parts: MeasuredPart[] | null;
}

interface BatchState {
  files: BatchFile[];
  /** TextGrids without a recording of the same name. */
  unmatched: { name: string; grid: TextGrid | null; problem?: string }[];
  groups: ReadonlySet<ColumnGroup>;
  /** Name of the tier whose labelled intervals are measured; null = whole files. */
  tier: string | null;
  doc: Doc | null;
  running: boolean;
}

export const batch = new Store<BatchState>({
  files: [],
  unmatched: [],
  groups: new Set<ColumnGroup>(["pitch", "formants", "intensity", "voice"]),
  tier: null,
  doc: null,
  running: false,
});

export function useBatch<U>(select: (s: BatchState) => U): U {
  return useSyncExternalStore(batch.subscribe, () => select(batch.get()));
}

/** Starts with the settings of the open recording, or the standard ones. */
export function prepare(): void {
  const { defaults, history } = store.get();
  if (!batch.get().doc && defaults) batch.set({ doc: history ? withoutCeilingChoices(withSetting(history.present, "formant", praatFormants(history.present.settings.formant))) : newDoc(defaults) });
}

const withSymbols = (grid: TextGrid): TextGrid => ({ ...grid, tiers: mapLabels(grid.tiers, fromCodes).tiers });

const stem = (name: string) => name.replace(/\.[^.]+$/, "").toLowerCase();
let nextId = 1;

/** `tier`: measure the labelled intervals of this tier, if the files have it. */
export async function addFiles(files: File[], tier?: string | null): Promise<void> {
  const grids = await Promise.all(
    files
      .filter((f) => /\.textgrid$/i.test(f.name))
      .map(async (f) => {
        try {
          return { name: f.name, grid: withSymbols(await engine.parseTextGrid(await f.arrayBuffer())) };
        } catch (e) {
          return { name: f.name, grid: null, problem: messageOf(e) };
        }
      }),
  );
  const audio = files.filter((f) => !/\.textgrid$/i.test(f.name));
  batch.set((s) => {
    const waiting = [...s.unmatched, ...grids];
    const all: BatchFile[] = [...s.files, ...audio.map((file) => ({ id: nextId++, file, grid: null, parts: null }))].map((f) => {
      const i = waiting.findIndex((g) => stem(g.name) === stem(f.file.name));
      if (i < 0) return f;
      const [g] = waiting.splice(i, 1);
      return { ...f, grid: g!.grid, gridProblem: g!.problem, parts: null };
    });
    const names = tierNames(all);
    const wanted = tier === undefined ? s.tier : tier;
    const chosen = wanted !== null && names.includes(wanted) ? wanted : null;
    return { files: chosen === s.tier ? all : all.map((f) => ({ ...f, parts: null })), unmatched: waiting, tier: chosen };
  });
  void run();
}

export const removeFile = (id: number) => batch.set((s) => ({ files: s.files.filter((f) => f.id !== id) }));
export const removeAll = () => batch.set({ files: [], unmatched: [], tier: null });

export function setTier(tier: string | null): void {
  batch.set((s) => ({ tier, files: s.files.map((f) => ({ ...f, parts: null })) }));
  void run();
}
export function toggleGroup(g: ColumnGroup): void {
  const groups = new Set(batch.get().groups);
  if (!groups.delete(g)) groups.add(g);
  // The others are measured in any case.
  const missing = g === "spectrum" && groups.has(g);
  batch.set((s) => ({ groups, files: missing ? s.files.map((f) => ({ ...f, parts: null })) : s.files }));
  void run();
}
export function changeSettings(f: (d: Doc) => Doc): void {
  prepare();
  const { doc } = batch.get();
  if (!doc) return;
  const next = f(doc);
  if (next === doc) return;
  batch.set((s) => ({ doc: next, files: s.files.map((x) => ({ ...x, parts: null })) }));
  void run();
}

/** Interval tiers of all files, in order of appearance. */
export function tierNames(files: BatchFile[]): string[] {
  const names = files.flatMap((f) => f.grid?.tiers.filter((t) => t.type === "intervals").map((t) => t.name) ?? []);
  return [...new Set(names)];
}

/** `further`: also the bands of the spectrum and the glottal-to-noise excitation ratio. */
async function measure(f: BatchFile, doc: Doc, tier: string | null, further: boolean): Promise<MeasuredPart[]> {
  const file = f.file.name;
  const failed = (problem: string): MeasuredPart[] => [{ file, from: 0, to: 0, measurements: null, problem }];
  try {
    const intervals = f.grid?.tiers.find((t) => t.type === "intervals" && t.name === tier);
    if (tier !== null) {
      if (f.gridProblem) return failed(f.gridProblem);
      if (!f.grid) return failed("No TextGrid with the same name");
      if (intervals?.type !== "intervals") return failed(`The TextGrid has no tier "${tier}"`);
    }
    const bytes = await f.file.arrayBuffer();
    // The file that is open in Analyze has its corrections of pitch and pulses here too.
    const { recording, history } = store.get();
    const open = history?.present;
    const same = !!recording && !!open && !open.sound.length && !!(open.pitchEdits || open.pulseEdits) && (await audioKey({ type: "file", bytes })) === recording.key;
    const info = await engine.open(bytes);
    const settings = same ? await measuring(fitting(engine), info.id, { ...doc, pitchEdits: open.pitchEdits, pulseEdits: open.pulseEdits }) : doc.settings;
    try {
      const wanted =
        intervals?.type === "intervals"
          ? intervals.intervals
              .filter((v) => v.text.trim() && v.start < info.duration)
              .map((v) => ({ from: v.start, to: Math.min(v.end, info.duration), tier: intervals.name, label: v.text }))
          : [{ from: 0, to: info.duration }];
      if (!wanted.length) return failed(`Tier "${tier}" has no labelled intervals`);
      const parts: MeasuredPart[] = [];
      for (const w of wanted) {
        const measurements = await engine.measure(info.id, settings, w.from, w.to, "batch");
        const more = further ? await engine.measureMore(info.id, moreSettings(doc), w.from, w.to, ["spectrum", "ltas", "gne"], "batch") : null;
        const problem = [...new Set([measurements, more].flatMap((m) => Object.values(m?.problems ?? {})))].join(" ") || undefined;
        parts.push({ file, ...w, measurements, more, problem });
      }
      return parts;
    } finally {
      void engine.close(info.id).catch(() => {});
    }
  } catch (e) {
    return failed(messageOf(e));
  }
}

let active = false;

/** Measures the files that wait, one after the other. A file whose settings changed meanwhile is measured again. */
async function run(): Promise<void> {
  if (active) return;
  prepare();
  active = true;
  batch.set({ running: true });
  try {
    for (;;) {
      const { files, doc, tier, groups } = batch.get();
      const next = files.find((f) => f.parts === null);
      if (!next || !doc) break;
      const further = groups.has("spectrum");
      const parts = await measure(next, doc, tier, further);
      batch.set((s) =>
        s.doc === doc && s.tier === tier && s.groups.has("spectrum") === further ? { files: s.files.map((f) => (f.id === next.id && f.grid === next.grid ? { ...f, parts } : f)) } : {},
      );
    }
  } finally {
    active = false;
    batch.set({ running: false });
  }
}
