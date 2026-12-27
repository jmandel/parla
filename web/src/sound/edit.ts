// Working on the sound itself: what the Sound part of Edit can do.
import { notify, report } from "../actions";
import type { SoundSource } from "../doc/doc";
import { moveTimes } from "../doc/tiers";
import { engine } from "../engine-instance";
import type { EditStep, FilterScale, SoundFilter, TextGrid } from "../engine/types";
import { plain } from "../format";
import { type StoredAudio, audioKey, saveAudio } from "../storage";
import { type State, Store, store } from "../store";
import type { Range } from "../view/timeline";
import { type NewStep, doStep, settled } from "./change";

interface Clip {
  /** Of the recording that it was copied from. */
  key: string;
  copied: NonNullable<SoundSource["copied"]>;
  sources: Record<string, SoundSource>;
  labels: TextGrid;
  sampleRate: number;
  channels: number;
}

/** `clip` stays when another recording is opened. */
export const editor = new Store<{ zero: boolean; clip: Clip | null }>({ zero: true, clip: null });

/** A name that no other document uses either: a copied stretch takes its sources along. */
const newName = () => crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;

const attempt = (p: Promise<void>) => void p.catch(report);

/** Times at zero crossings of the first channel, if that is wanted; the ends of the recording stay. */
async function atZero(s: State, r: Range): Promise<Range> {
  const { id, duration } = s.recording!.info;
  if (!editor.get().zero) return r;
  const zero = await engine.nearestZeroCrossings(id, 0, [r.from, r.to]);
  const at = (t: number, z: number) => (t <= 0 || t >= duration || Number.isNaN(z) ? t : z);
  const [from, to] = [at(r.from, zero[0]!), at(r.to, zero[1]!)];
  // A very short stretch may lie between two crossings.
  return from < to || r.from === r.to ? { from, to } : r;
}

/** For `NewStep.moved`. */
const ends = (from: Range, to: Range) => [[from.from, to.from], [from.to, to.to]] as const;

const chosen = (s: State): Range | null => (s.selection && s.selection.to > s.selection.from ? s.selection : null);
const all = (s: State): Range => ({ from: 0, to: s.recording!.info.duration });

/** A step on the selection. */
export const onSelection = (step: (r: Range) => EditStep) =>
  attempt(doStep(async (s) => {
    const r = chosen(s);
    if (!r) return null;
    const at = await atZero(s, r);
    return { step: step(at), moved: ends(r, at) };
  }));

/** On the selection, or on everything. */
export const onPart = (step: (r: Range) => EditStep) =>
  attempt(doStep(async (s) => ({ step: step(chosen(s) ? await atZero(s, chosen(s)!) : all(s)) })));

export const onEverything = (step: EditStep, notice = "") => attempt(doStep(() => ({ step }), notice));

export const filterPart = (filter: SoundFilter, scale: FilterScale) => onPart((r) => ({ kind: "filter", ...r, filter, scale }));

export const insertSilence = (duration: number) =>
  attempt(doStep(async (s) => {
    if (!s.selection) return null;
    const cursor = { from: s.selection.from, to: s.selection.from };
    const at = await atZero(s, cursor);
    return { step: { kind: "insertSilence", at: at.from, duration }, moved: ends(cursor, at) };
  }));

// ---- Cut, copy, paste

async function copied(s: State): Promise<{ clip: Clip; range: Range; moved: NewStep["moved"] } | null> {
  const r = chosen(s);
  if (!r || !s.recording || !s.history) return null;
  const range = await atZero(s, r);
  const { sound, sources } = s.history.present;
  const tiers = moveTimes(s.history.present.tiers, ends(r, range), s.recording.info.duration);
  const { info, key } = s.recording;
  const labels = await engine.textGridPart({ xmin: 0, xmax: info.duration, tiers }, range.from, range.to);
  return { range, moved: ends(r, range), clip: { key, copied: { steps: sound, ...range }, sources, labels, sampleRate: info.sampleRate, channels: info.channels } };
}

export const copy = () =>
  attempt(settled(async () => {
    const c = await copied(store.get());
    if (c) editor.set({ clip: c.clip });
  }));

export const cut = () =>
  attempt(doStep(async (s) => {
    const c = await copied(s);
    if (!c) return null;
    editor.set({ clip: c.clip });
    return { step: { kind: "cut", ...c.range }, moved: c.moved };
  }));

/** Without the clipboard. */
export const removeSelection = () => onSelection((r) => ({ kind: "cut", ...r }));

/** What has to be converted to fit, in words. */
const conversion = (s: State, { sampleRate, channels }: { sampleRate: number; channels: number }): string => {
  const own = s.recording!.info;
  return [
    sampleRate !== own.sampleRate ? `resampled from ${plain(sampleRate)} to ${plain(own.sampleRate)} Hz` : "",
    channels !== own.channels ? (own.channels === 1 ? "converted to mono" : `given ${own.channels} channels`) : "",
  ].filter(Boolean).join(" and ");
};

/** At the cursor, over the selection, or else at the end. */
export function paste(): void {
  const { clip } = editor.get();
  if (!clip) return notify("Nothing has been copied yet.");
  const words = store.get().recording ? conversion(store.get(), clip) : "";
  attempt(doStep(async (s): Promise<NewStep> => {
    const end = s.recording!.info.duration;
    const place = s.selection ?? { from: end, to: end };
    const r = await atZero(s, place);
    const source = newName();
    const own = clip.key === s.recording!.key;
    return {
      step: { kind: "paste", ...r, source },
      sources: { ...clip.sources, [source]: { copied: clip.copied, ...(own ? {} : { audio: clip.key }), ...(words ? { convert: true } : {}) } },
      inserted: clip.labels,
      moved: ends(place, r),
    };
  }, words ? `What was pasted has been ${words}.` : ""));
}

// ---- Other files

/** `use` makes the step from the name of the source. */
export const withFile = (file: File, use: (source: string, s: State) => EditStep | null, needs: "channels" | "all" = "all") =>
  attempt((async () => {
    const audio: StoredAudio = { type: "file", bytes: await file.arrayBuffer() };
    // The engine says here if the file is no sound, before anything is stored.
    const info = await engine.open(audio.bytes.slice(0));
    void engine.close(info.id).catch(() => {});
    const key = await audioKey(audio);
    await saveAudio(key, audio);
    const now = store.get();
    if (!now.recording) return;
    const words = conversion(now, needs === "channels" ? { ...info, channels: now.recording.info.channels } : info);
    await doStep((s) => {
      const source = newName();
      const step = use(source, s);
      return step && { step, sources: { [source]: { audio: key, name: file.name, ...(words ? { convert: true } : {}) } } };
    }, words ? `“${file.name}” has been ${words}.` : "");
  })());
