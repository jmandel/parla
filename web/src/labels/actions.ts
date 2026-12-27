// What can be done with labels and boundaries, apart from changing one: search, symbols, zero crossings, parts as files.
import { useSyncExternalStore } from "react";
import { editLabel, editTiers, focusItem, notify, report, select } from "../actions";
import * as tiers from "../doc/tiers";
import { nearestCrossing } from "../doc/zero";
import { engine } from "../engine-instance";
import type { AnnotationTier, RecordingInfo } from "../engine/types";
import { Store, store } from "../store";
import { zip } from "../trials/engine/zip";
import { type Place, type Query, find, replaceAll, replaced } from "./search";

interface Tools {
  /** The panes in the panel. */
  search: boolean;
  symbols: boolean;
  query: Query;
  replacement: string;
}
export const tools = new Store<Tools>({ search: false, symbols: false, query: { text: "", match: "contains", tier: null }, replacement: "" });
export const useTools = () => useSyncExternalStore(tools.subscribe, tools.get);

const present = () => store.get().history?.present.tiers ?? [];

/** The query, without a tier that is gone. */
export const queryFor = (list: AnnotationTier[], q: Query): Query => (q.tier !== null && q.tier >= list.length ? { ...q, tier: null } : q);

export const setQuery = (q: Partial<Query>) => tools.set((t) => ({ query: { ...t.query, ...q } }));

export function openSearch(q: Partial<Query> = {}): void {
  tools.set((t) => ({ search: true, query: { ...t.query, ...q } }));
  setTimeout(() => {
    const field = document.querySelector<HTMLInputElement>(".search-pane input[type=search]");
    field?.scrollIntoView({ block: "nearest" });
    field?.focus();
    field?.select();
  });
}

const matches = (): Place[] => {
  try {
    return find(present(), queryFor(present(), tools.get().query));
  } catch {
    return [];
  }
};

/** Which match is the current label; -1 if none is. */
export const currentMatch = (places: Place[]): number => {
  const { focus } = store.get();
  return focus ? places.findIndex((p) => p.tier === focus.tier && p.item === focus.item) : -1;
};

/** The next or previous match, from the current label or the cursor on, and around the end. */
export function goToMatch(by: 1 | -1): void {
  const places = matches();
  if (!places.length) return;
  const at = currentMatch(places);
  if (at >= 0) return show(places[(at + by + places.length) % places.length]!);
  const time = store.get().selection?.from ?? 0;
  const start = (p: Place) => tiers.itemRange(present()[p.tier]!, p.item)!.from;
  const later = places.findIndex((p) => start(p) >= time);
  show(by === 1 ? places[later < 0 ? 0 : later]! : places.at(later <= 0 ? -1 : later - 1)!);
}
const show = ({ tier, item }: Place) => focusItem(tier, item);

/** Replaces in the current label if it matches, and goes on to the next one. */
export function replaceHere(): void {
  const places = matches();
  const at = currentMatch(places);
  if (at < 0) return goToMatch(1);
  const { query, replacement } = tools.get();
  const { tier, item } = places[at]!;
  editTiers((t) => tiers.setText(t, tier, item, replaced(tiers.itemText(t[tier]!, item), query, replacement)));
  const next = matches().find((p) => p.tier > tier || (p.tier === tier && p.item > item)) ?? matches()[0];
  if (next) show(next);
}

export function replaceEverywhere(): void {
  const { query, replacement } = tools.get();
  const r = replaceAll(present(), queryFor(present(), query), replacement);
  editTiers(() => r.tiers);
  notify(r.changed === 1 ? "1 label changed." : `${r.changed} labels changed.`);
}

// ---- Phonetic symbols

/** Into the label that is being edited, or at the end of the current one. */
export function insertSymbol(symbol: string): void {
  const field = () => document.querySelector<HTMLInputElement>(".label-editor");
  const insert = (input: HTMLInputElement) => {
    input.focus();
    input.setRangeText(symbol, input.selectionStart ?? 0, input.selectionEnd ?? 0, "end");
  };
  const open = field();
  if (open) return insert(open);
  editLabel();
  if (!store.get().editingLabel) return notify("Click a label first.");
  setTimeout(() => {
    const input = field();
    if (!input) return;
    input.setSelectionRange(input.value.length, input.value.length);
    insert(input);
  });
}

// ---- Zero crossings

/** Praat's "nearest zero crossing", in the first channel. */
export async function zeroNear({ id, sampleRate, duration }: RecordingInfo, time: number): Promise<number | null> {
  const n = Math.round(duration * sampleRate);
  for (let half = 0.02; ; half *= 8) {
    const first = Math.max(0, Math.floor((time - half) * sampleRate));
    const end = Math.min(n, Math.ceil((time + half) * sampleRate));
    const samples = (await engine.samples(id, first / sampleRate, end / sampleRate))[0]!;
    const found = nearestCrossing({ samples, first, rate: sampleRate }, time);
    if (found.sure || (first === 0 && end === n)) return found.time;
  }
}

const NONE = "There is no zero crossing in this recording.";

/** Marks of a tier; without `only`, all of them. */
export async function marksToZero(tier: number, only?: number): Promise<void> {
  const { recording, view } = store.get();
  const t = present()[tier];
  if (!recording || !t) return;
  try {
    const to = new Map<number, number>();
    const times = tiers.marks(t);
    for (const [i, time] of times.entries()) {
      if (only !== undefined && i !== only) continue;
      const zero = await zeroNear(recording.info, time);
      if (zero === null) return notify(NONE);
      to.set(i, zero);
    }
    // Something else may have been changed meanwhile.
    if (present()[tier] !== t) return;
    editTiers((all) => tiers.moveMarks(all, tier, to, view.duration));
    const { focus } = store.get();
    if (only !== undefined && focus?.mark === only) {
      const at = tiers.marks(present()[tier]!)[only]!;
      select({ from: at, to: at });
      store.set({ focus });
    }
  } catch (e) {
    report(e);
  }
}

export async function selectionToZero(): Promise<void> {
  const { recording, selection } = store.get();
  if (!recording || !selection) return;
  try {
    const [from, to] = await Promise.all([zeroNear(recording.info, selection.from), zeroNear(recording.info, selection.to)]);
    if (from === null || to === null) return notify(NONE);
    if (store.get().selection === selection) select({ from, to });
  } catch (e) {
    report(e);
  }
}

// ---- Labelled parts as files

/** Characters that some system does not allow in the name of a file. */
const plain = (label: string) => label.trim().replace(/[\\/:*?"<>|\u0000-\u001f]/g, "_").replace(/^\.+|\.+$/g, "_").slice(0, 60);

/** Intervals that match the query; without one, those with a label. */
export function partsFor(list: AnnotationTier[], q: Query): Place[] {
  const places = q.text || q.match === "whole" ? find(list, q) : list.flatMap((t, tier) => (q.tier === null || q.tier === tier ? tiers.tierItems(t).flatMap((v, item) => (v.text.trim() ? [{ tier, item }] : [])) : []));
  return places.filter((p) => list[p.tier]!.type === "intervals");
}

/** Each part as a WAV file and a TextGrid with all tiers, in one zip. */
export async function labelledParts(places: Place[], name: string): Promise<{ bytes: Uint8Array; clipped: number }> {
  const { recording } = store.get();
  const list = present();
  const width = String(places.length).length;
  const files: { path: string; bytes: Uint8Array }[] = [];
  let clipped = 0;
  for (const [i, p] of places.entries()) {
    const range = tiers.itemRange(list[p.tier]!, p.item)!;
    const base = `${name} ${String(i + 1).padStart(width, "0")} ${plain(tiers.itemText(list[p.tier]!, p.item))}`.trim();
    const wav = await engine.encodeWav(recording!.info.id, range.from, range.to);
    clipped += wav.clipped;
    const grid = await engine.writeTextGrid({ xmin: 0, xmax: range.to - range.from, tiers: tiers.partOf(list, range) });
    files.push({ path: `${base}.wav`, bytes: wav.bytes }, { path: `${base}.TextGrid`, bytes: new TextEncoder().encode(grid) });
  }
  return { bytes: zip(files), clipped };
}
