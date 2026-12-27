// The Vowels mode: which vowels are shown, their measurements, and the synthetic vowel. Everything that is computed
// comes from the engine; this decides what to ask for.
import { useSyncExternalStore } from "react";
import * as player from "../audio/player";
import { openLabelled, openSamples, report, select, setMode, setView, stopPlaying } from "../actions";
import { type BatchFile, batch } from "../batch";
import { ceilingOf, speakerFor } from "../doc/doc";
import { tierItems } from "../doc/tiers";
import { engine, messageOf } from "../engine-instance";
import type {
  AnnotationTier, FormantSettings, FrequencyScale, RecordingInfo, VowelGroup, VowelPart, VowelPathChange, VowelPlace, VowelSoundSettings,
} from "../engine/types";
import { opened } from "../opening";
import { labelledSample } from "../samples";
import { Store, store } from "../store";
import { zoomToRange } from "../view/timeline";
import { vowelName, vowelTier, vowelsAmong } from "./labels";
import type { Ruler } from "./plane";
import { PUBLISHED, type SpeakerGroup } from "./published";

export type Source = "recording" | "batch" | "sample";

/** A recording with labels. */
interface Labelled {
  key: string;
  name: string;
  /** null: the open recording. */
  file: File | null;
  tiers: AnnotationTier[];
}

export interface Token {
  id: string;
  from: Labelled;
  /** As in the tier, and without stress. */
  text: string;
  label: string;
  start: number;
  end: number;
  /** F1 to F4; null where there is none. */
  formants: (number | null)[];
}

/** What a person chose; the rest follows from what is open. */
interface Choices {
  /** null: decided by what is there. */
  source: Source | null;
  tier: string | null;
  /** Labels that were ticked or unticked by hand. */
  ticks: Record<string, boolean>;
  scale: FrequencyScale;
  /** Size of the ellipses in standard deviations; 0 = none. */
  sigmas: number;
  part: VowelPart;
  /** Shorter vowels are left out, in seconds. */
  shortest: number;
  /** "table/group", "none", or null: decided by whose vowels are shown. */
  published: string | null;
  /** Of a steady synthetic vowel, in seconds. */
  duration: number;
  sound: VowelSoundSettings | null;
}

interface State extends Choices {
  sample: { files: Labelled[]; title: string } | null;
  tokens: Token[];
  /** Files measured so far, while there is more than one. */
  progress: { done: number; total: number } | null;
  problem: string | null;
  /** Of the vowels that are shown. */
  groups: VowelGroup[];
  published: string | null;
  marks: { label: string; group: VowelGroup }[];
  ruler: Ruler | null;
  chosen: { label: string; token: string | null } | null;
  /** The selection of the open recording, if it is no token. */
  selection: { f1: number; f2: number } | null;
  path: VowelPlace[];
  last: "token" | "vowel";
}

export const MIN_GROUP = 3;

export const vowels = new Store<State>({
  source: null, tier: null, ticks: {}, scale: "hertz", sigmas: 1.5, part: "middleHalf", shortest: 0, published: null, duration: 0.3, sound: null,
  sample: null, tokens: [], progress: null, problem: null, groups: [], marks: [], ruler: null, chosen: null, selection: null, path: [], last: "vowel",
});
export function useVowels<U>(select: (s: State) => U): U {
  return useSyncExternalStore(vowels.subscribe, () => select(vowels.get()));
}

const PREFERENCES = ["scale", "sigmas", "part", "shortest", "published", "duration", "sound"] as const;
try {
  vowels.set(JSON.parse(localStorage.getItem("parla-vowels") ?? "{}"));
} catch {
  // Unreadable or no storage: the standard choices.
}
vowels.subscribe((s, before) => {
  if (PREFERENCES.every((k) => s[k] === before[k])) return;
  try {
    localStorage.setItem("parla-vowels", JSON.stringify(Object.fromEntries(PREFERENCES.map((k) => [k, s[k]]))));
  } catch {
    // The choices last for this visit.
  }
});

// ---- What there is to show

const labelsOf = (tier: AnnotationTier) => tierItems(tier).map((i) => i.text);
const intervals = (tiers: AnnotationTier[]) => tiers.filter((t) => t.type === "intervals");
const hasVowels = (files: Labelled[]) => files.some((f) => vowelTier(intervals(f.tiers).map(labelsOf)) >= 0);

export interface Situation {
  source: Source;
  sources: Source[];
  files: Labelled[];
  tiers: string[];
  tier: string | null;
  settings: FormantSettings | null;
}

function remember<A extends unknown[], R>(f: (...a: A) => R): (...a: A) => R {
  let last: { on: A; value: R } | null = null;
  return (...on) => {
    if (!last || !last.on.every((x, i) => Object.is(x, on[i]))) last = { on, value: f(...on) };
    return last.value;
  };
}

const fromBatch = remember((files: BatchFile[]) =>
  files.flatMap((f): Labelled[] => (f.grid ? [{ key: `batch ${f.id}`, name: f.file.name, file: f.file, tiers: f.grid.tiers }] : [])));

const situate = remember((
  recording: ReturnType<typeof store.get>["recording"], tiers: AnnotationTier[] | undefined, own: FormantSettings | undefined,
  standard: FormantSettings | undefined, batchFiles: BatchFile[], batchSettings: FormantSettings | undefined,
  sample: State["sample"], wantedSource: Source | null, wantedTier: string | null,
): Situation => {
  const open: Labelled[] = recording && tiers ? [{ key: recording.key, name: recording.name, file: null, tiers }] : [];
  const many = fromBatch(batchFiles);
  const sources: Source[] = [...(open.length ? ["recording" as const] : []), ...(many.length ? ["batch" as const] : []), "sample"];
  // A person's own vowels come first; the sample only fills a page on which nothing is open.
  const suggested: Source = hasVowels(open) ? "recording" : hasVowels(many) ? "batch" : open.length ? "recording" : "sample";
  const source = wantedSource && sources.includes(wantedSource) ? wantedSource : suggested;
  const files = source === "recording" ? open : source === "batch" ? many : (sample?.files ?? []);
  const names = [...new Set(files.flatMap((f) => intervals(f.tiers).map((t) => t.name)))];
  const all = names.map((n) => files.flatMap((f) => intervals(f.tiers).filter((t) => t.name === n).flatMap(labelsOf)));
  const best = vowelTier(all);
  const tier = wantedTier !== null && names.includes(wantedTier) ? wantedTier : best >= 0 ? names[best]! : null;
  const female = standard && { ...standard, ceiling: ceilingOf("female") };
  const settings = (source === "recording" ? own : source === "batch" ? batchSettings : female) ?? standard ?? null;
  return { source, sources, files, tiers: names, tier, settings };
});

export function situation(): Situation {
  const s = store.get();
  const v = vowels.get();
  const b = batch.get();
  return situate(
    s.recording, s.history?.present.tiers, s.history?.present.settings.formant, s.defaults?.formant, b.files, b.doc?.settings.formant, v.sample, v.source, v.tier,
  );
}
export function useSituation(): Situation {
  return useSyncExternalStore((f) => {
    const all = [store.subscribe(f), batch.subscribe(f), vowels.subscribe(f)];
    return () => all.forEach((stop) => stop());
  }, situation);
}

export const ticked = (s: { ticks: Record<string, boolean> }, among: Set<string>, label: string) => s.ticks[label] ?? among.has(label);

/** The vowels that are drawn and counted. */
export const shownTokens = remember((tokens: Token[], ticks: Record<string, boolean>, shortest: number): Token[] => {
  const among = vowelsAmong(tokens.map((t) => t.text));
  return tokens.filter((t) => ticked({ ticks }, among, t.label) && t.end - t.start >= shortest - 1e-9 && t.formants[0] != null && t.formants[1] != null);
});
export const useShown = (): Token[] => useVowels((s) => shownTokens(s.tokens, s.ticks, s.shortest));

const GROUPS: Record<string, SpeakerGroup> = { male: "men", female: "women", child: "children" };
export function publishedNow({ source, settings }: Situation, tokens: Token[], choice: string | null): string {
  if (choice) return choice;
  // Beside a person's own vowels nothing is assumed about their language.
  if (source !== "sample" && tokens.length) return "none";
  return `hillenbrand-1995/${GROUPS[speakerFor(settings?.ceiling ?? 0) ?? "female"]}`;
}

// ---- Measuring

/** Files that are open in the engine to be measured or heard, the latest last. */
const openFiles = new Map<string, Promise<RecordingInfo>>();
const KEEP_OPEN = 4;
function infoOf(from: Labelled): Promise<RecordingInfo> {
  if (!from.file) {
    const recording = store.get().recording;
    return recording?.key === from.key ? Promise.resolve(recording.analysed) : Promise.reject(new Error("This recording is no longer open."));
  }
  const info = openFiles.get(from.key) ?? from.file.arrayBuffer().then((b) => engine.open(b));
  openFiles.delete(from.key);
  openFiles.set(from.key, info);
  info.catch(() => openFiles.delete(from.key));
  for (const [key, old] of openFiles) {
    if (openFiles.size <= KEEP_OPEN) break;
    openFiles.delete(key);
    void old.then((i) => engine.close(i.id)).catch(() => {});
  }
  return info;
}

const measured = new Map<string, Token[]>();

async function measure(from: Labelled, tier: string, settings: FormantSettings, part: VowelPart): Promise<Token[]> {
  const wanted = intervals(from.tiers).filter((t) => t.name === tier).flatMap(tierItems).filter((i) => i.text.trim());
  if (!wanted.length) return [];
  const key = JSON.stringify([from.key, settings, part, wanted]);
  const known = measured.get(key);
  if (known) return known.map((t) => ({ ...t, from }));
  const info = await infoOf(from);
  const parts = wanted.filter((i) => i.start < info.duration).map((i) => ({ ...i, end: Math.min(i.end, info.duration) }));
  const results = await engine.vowels(info.id, settings, parts, part, "vowels");
  const tokens = parts.map((i, k): Token => ({
    id: `${from.key} ${i.start}`, from, text: i.text.trim(), label: vowelName(i.text), start: i.start, end: i.end, formants: results[k]!.formants,
  }));
  measured.set(key, tokens);
  if (measured.size > 200) measured.delete(measured.keys().next().value!);
  return tokens;
}

/** Runs a computation again when what it depends on changes; an older one stops. */
function follow(on: () => unknown[] | null, run: (current: () => boolean) => Promise<void>): () => void {
  let last: unknown[] | null = null;
  let round = 0;
  return () => {
    if (store.get().mode !== "vowels") return;
    const next = on();
    if (!next || (last && last.length === next.length && last.every((x, i) => Object.is(x, next[i])))) return;
    last = next;
    const mine = ++round;
    run(() => mine === round).catch((e) => {
      if (mine === round) vowels.set({ problem: messageOf(e), progress: null });
    });
  };
}

const followSample = follow(
  () => (situation().source === "sample" && !vowels.get().sample ? ["sample"] : null),
  async () => {
    const { files, title } = await labelledSample("batch");
    vowels.set({ sample: { title, files: files.map((f) => ({ key: `sample ${f.file.name}`, name: f.file.name, file: f.file, tiers: f.grid.tiers })) } });
  },
);

const followTokens = follow(
  () => {
    const { files, tier, settings } = situation();
    return settings ? [files, tier, settings, vowels.get().part] : null;
  },
  async (current) => {
    const { files, tier, settings } = situation();
    const { part } = vowels.get();
    if (tier === null || !settings) {
      vowels.set({ tokens: [], progress: null, problem: null });
      return opened();
    }
    const all: Token[] = [];
    const problems: string[] = [];
    for (const [i, f] of files.entries()) {
      try {
        all.push(...(await measure(f, tier, settings, part)));
      } catch (e) {
        problems.push(files.length > 1 ? `${f.name}: ${messageOf(e)}` : messageOf(e));
      }
      if (!current()) return;
      if (files.length > 1) vowels.set({ progress: { done: i + 1, total: files.length } });
    }
    const chosen = vowels.get().chosen;
    vowels.set({
      tokens: all, progress: null, problem: problems.join(" ") || null,
      chosen: chosen && all.some((t) => t.label === chosen.label) ? { ...chosen, token: all.some((t) => t.id === chosen.token) ? chosen.token : null } : null,
    });
    opened();
  },
);

const followGroups = follow(
  () => {
    const { tokens, ticks, shortest, scale, sigmas } = vowels.get();
    return [shownTokens(tokens, ticks, shortest), scale, sigmas];
  },
  async (current) => {
    const { tokens, ticks, shortest, scale, sigmas } = vowels.get();
    const marks = shownTokens(tokens, ticks, shortest).map((t) => ({ label: t.label, f1: t.formants[0]!, f2: t.formants[1]! }));
    const groups = marks.length ? await engine.summariseVowels(marks, scale, { sigmas: sigmas || 1 }) : [];
    if (current()) vowels.set({ groups });
  },
);

const followRuler = follow(
  () => [vowels.get().scale],
  async (current) => {
    const hertz = Float64Array.from({ length: 1200 }, (_, i) => 20 + i * 5);
    const scaled = await engine.toScale(hertz.slice(), vowels.get().scale);
    if (current()) vowels.set({ ruler: { hertz, scaled } });
  },
);

const followPublished = follow(
  () => [publishedNow(situation(), vowels.get().tokens, vowels.get().published), vowels.get().scale],
  async (current) => {
    const [id, group] = publishedNow(situation(), vowels.get().tokens, vowels.get().published).split("/");
    const table = PUBLISHED.find((t) => t.id === id);
    if (!table) return vowels.set({ marks: [] });
    const rows = (await table.load()).flatMap((v) => (v.group === group && v.f1 && v.f2 ? [{ label: v.ipa, f1: v.f1, f2: v.f2 }] : []));
    const groups = await engine.summariseVowels(rows, vowels.get().scale, { sigmas: 1 });
    if (current()) vowels.set({ marks: groups.map((g) => ({ label: g.label, group: g })) });
  },
);

/** The selection of the open recording as a cross, for recordings without labels. */
const followSelection = follow(
  () => {
    const s = store.get();
    const { source, settings } = situation();
    return [source === "recording" ? s.recording?.analysed.id : null, s.selection, settings, vowels.get().part];
  },
  async (current) => {
    const s = store.get();
    const r = s.selection;
    const { source, settings } = situation();
    if (source !== "recording" || !s.recording || !settings || !r || r.from === r.to) return vowels.set({ selection: null });
    const [m] = await engine.vowels(s.recording.analysed.id, settings, [{ start: r.from, end: r.to }], vowels.get().part, "selection");
    const [f1, f2] = m!.formants;
    if (current()) vowels.set({ selection: f1 != null && f2 != null ? { f1, f2 } : null });
  },
);

function update(): void {
  for (const f of [followSample, followRuler, followTokens, followGroups, followPublished, followSelection]) f();
}
// With something else open, the choice between sources is made anew.
store.subscribe((s, before) => {
  if (s.recording?.key !== before.recording?.key) vowels.set({ source: null, tier: null, chosen: null });
});
batch.subscribe((s, before) => {
  if (s.files.length !== before.files.length) vowels.set({ source: null, tier: null });
});
for (const s of [store, batch, vowels]) s.subscribe(update);

// ---- What the user can do

export function choose(label: string | null, token: Token | null = null): void {
  vowels.set({ chosen: label === null ? null : { label, token: token?.id ?? null }, ...(token ? { last: "token" as const } : {}) });
  // In the open recording, the vowel is selected as well.
  if (token && !token.from.file) select({ from: token.start, to: token.end });
}

async function sound(samples: Float32Array[], sampleRate: number): Promise<void> {
  store.set({ playing: { what: "vowel", from: 0 } });
  await player.play(samples, sampleRate, () => store.set({ playing: null }));
}

export async function playToken(t: Token): Promise<void> {
  stopPlaying();
  choose(t.label, t);
  try {
    const info = await infoOf(t.from);
    await sound(await engine.samples(info.id, t.start, t.end), info.sampleRate);
  } catch (e) {
    report(e);
  }
}

export const soundSettings = (): VowelSoundSettings | null => vowels.get().sound ?? store.get().defaults?.vowelSound ?? null;

let latest = 0;
/** Makes a place or a glide sound, and keeps it. */
export async function playPath(path: VowelPlace[]): Promise<void> {
  const settings = soundSettings();
  if (!settings || !path.length) return;
  stopPlaying();
  vowels.set({ path, last: "vowel" });
  const mine = ++latest;
  try {
    const { samples, sampleRate } = await engine.vowelSound(settings, path, vowels.get().duration);
    if (mine === latest) await sound([samples], sampleRate);
  } catch (e) {
    report(e);
  }
}

export const pathDuration = (path: VowelPlace[], steady: number) => (path.length > 1 ? path.at(-1)!.time : steady);

export async function changePath(change: VowelPathChange): Promise<void> {
  const { path } = vowels.get();
  if (path.length) await engine.changeVowelPath(path, change).then(playPath).catch(report);
}

export function setDuration(seconds: number): void {
  if (vowels.get().path.length > 1) void changePath({ duration: seconds });
  else {
    vowels.set({ duration: seconds });
    void playPath(vowels.get().path);
  }
}

/** Space: what sounded last. */
export function playLast(): void {
  const { last, chosen, tokens, path } = vowels.get();
  const token = tokens.find((t) => t.id === chosen?.token);
  if (last === "token" && token) void playToken(token);
  else void playPath(path);
}

const vowelFile = (path: VowelPlace[]) =>
  path.length === 1 ? `vowel F1 ${Math.round(path[0]!.f1)} F2 ${Math.round(path[0]!.f2)}.wav` : "glide.wav";

/** The synthetic vowel as a recording; the caller closes it. */
export async function synthetic(): Promise<{ info: RecordingInfo; name: string }> {
  const { path, duration } = vowels.get();
  return { info: await engine.vowelRecording(soundSettings()!, path, duration), name: vowelFile(path) };
}

export async function analyzeSynthetic(): Promise<void> {
  try {
    const { info, name } = await synthetic();
    const samples = await engine.samples(info.id, 0, info.duration);
    void engine.close(info.id).catch(() => {});
    setMode("analyze");
    await openSamples(samples, info.sampleRate, name);
  } catch (e) {
    report(e);
  }
}

/** Shows a vowel in its recording, with some sound around it. */
export async function openToken(t: Token): Promise<void> {
  try {
    const { source, settings, tier } = situation();
    if (t.from.file) {
      await openLabelled(t.from.file, t.from.tiers, settings);
      // Coming back to Vowels shows the same vowels again, not only those of this file.
      vowels.set({ source });
    }
    setMode("analyze");
    const range = { from: t.start, to: t.end };
    select(range);
    setView(zoomToRange(store.get().view, range, 1.5));
    const tiers = store.get().history?.present.tiers ?? [];
    const at = tiers.findIndex((x) => x.name === tier);
    const item = at < 0 ? -1 : tierItems(tiers[at]!).findIndex((i) => i.start === t.start);
    if (item >= 0) store.set({ focus: { tier: at, item, mark: null } });
  } catch (e) {
    report(e);
  }
}
