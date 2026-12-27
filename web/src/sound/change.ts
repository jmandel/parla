// The sound of the document: made by the engine from the opened recording and the steps. A step, or going back over one,
// changes the recording, the document and the selection together, when everything is ready.
import type { Doc, SoundSource } from "../doc/doc";
import { type History, change } from "../doc/history";
import { moveTimes } from "../doc/tiers";
import { engine } from "../engine-instance";
import type { EditSource, EditSources, EditStep, RecordingInfo, TextGrid, TimeChange } from "../engine/types";
import { loadAudio } from "../storage";
import { type Recording, type State, store } from "../store";
import { type Range, type View, windowAt } from "../view/timeline";
import { follow, lossNotice } from "./follow";
import { moveCorrections } from "./corrections";
import { contourSettings, fit, pitchPointsOf } from "./fit";

// ---- One change at a time

let waiting = 0;
let queue: Promise<unknown> = Promise.resolve();
/** Changes of the sound wait for each other. */
export function inTurn<T>(f: () => Promise<T>): Promise<T> {
  waiting++;
  const mine = queue.then(f).finally(() => waiting--);
  queue = mine.catch(() => {});
  return mine;
}
export const changing = () => waiting > 0;

// ---- Sources

/** Other recordings that this document uses, open in the engine, by their key. */
const open = new Map<string, Promise<RecordingInfo>>();

function opened(key: string): Promise<RecordingInfo> {
  let info = open.get(key);
  if (!info) {
    info = loadAudio(key).then((audio) => {
      if (!audio) throw new Error("A recording that this one uses is no longer stored in this browser.");
      return audio.type === "file" ? engine.open(audio.bytes) : engine.openSamples(audio.channels, audio.sampleRate);
    });
    open.set(key, info);
    info.catch(() => open.delete(key));
  }
  return info;
}

/** The recording was closed: its sources are too. */
export function closeSources(): void {
  for (const info of open.values()) void info.then((i) => engine.close(i.id)).catch(() => {});
  open.clear();
}

type Own = Pick<Recording, "key" | "opened">;

async function forEngine(own: Own, sources: Record<string, SoundSource>): Promise<EditSources> {
  const all = Object.entries(sources).map(async ([name, { audio, copied, convert }]): Promise<[string, EditSource]> => {
    const recording = audio !== undefined && audio !== own.key ? (await opened(audio)).id : undefined;
    if (copied) return [name, { ...copied, convert, ...(recording === undefined ? {} : { recording }) }];
    // The opened recording itself, whole, when it was chosen as a file.
    return [name, recording === undefined ? { steps: [], from: 0, to: own.opened.duration, convert } : { recording, convert }];
  });
  return Object.fromEntries(await Promise.all(all));
}

type Sounding = Pick<Doc, "sound" | "sources" | "channel">;
const sameSound = (a: Sounding, b: Sounding) => a.sound === b.sound && a.channel === b.channel;

/** The sound of a document, what is analysed of it, and what each step did to time. `now`: a sound that is made already. */
export async function soundOf(own: Own, d: Sounding, now?: RecordingInfo) {
  let info = own.opened;
  let changes: TimeChange[][] = [];
  if (now) info = now;
  else if (d.sound.length) ({ changes, ...info } = await engine.edit(own.opened.id, d.sound, await forEngine(own, d.sources)));
  const analysed = d.channel !== null && d.channel < info.channels && info.channels > 1 ? await engine.oneChannel(info.id, d.channel) : info;
  return { info: info as RecordingInfo, analysed: analysed as RecordingInfo, changes };
}

/** Closes what the new state of the recording does not use any more. With steps, the engine has closed the last result itself. */
function closeOld(old: Recording, now: Pick<Recording, "info" | "analysed">): void {
  const used = new Set([now.info.id, now.analysed.id, old.opened.id]);
  for (const { id } of [old.analysed, old.info]) if (!used.has(id)) void engine.close(id).catch(() => {});
}

// ---- Steps

/** The view for another duration: all if all was seen, else the same part as far as it is there. */
export const refitted = (v: View, duration: number): View =>
  v.from <= 0 && v.to >= v.duration ? windowAt(duration, 0, duration) : windowAt(duration, v.from, Math.min(v.to - v.from, duration));

export interface NewStep {
  step: EditStep;
  /** Used by the step. */
  sources?: Record<string, SoundSource>;
  /** Where the ends of the selection went, to zero crossings: boundaries there go along, or a splinter of a label would stay. */
  moved?: readonly (readonly [from: number, to: number])[];
  /** Labels of what is pasted. */
  inserted?: TextGrid | null;
}

type Make = (s: State) => Promise<NewStep | null> | NewStep | null;

async function apply(make: Make, notice: string): Promise<void> {
  const start = store.get();
  const wanted = await make(start);
  const { recording, history } = start;
  if (!wanted || !recording || !history) return;
  const { step, sources = {}, inserted = null, moved: ends = [] } = wanted;
  const base = history.present;
  const next = { sound: [...base.sound, step], sources: { ...base.sources, ...sources } };
  const { info, analysed, changes } = await soundOf(recording, { ...base, ...next });
  const did = changes.at(-1) ?? [];
  for (;;) {
    // A label may have been changed in the meantime.
    const { history: h, selection, view, recording: now } = store.get();
    if (!h || now?.key !== recording.key) return;
    const [followed, moved] = await Promise.all([
      follow(engine, did.length ? { ...h.present, tiers: moveTimes(h.present.tiers, ends, recording.info.duration) } : h.present, step, did, selection, recording.info.duration, info.duration, inserted),
      moveCorrections(engine, h.present, step, did),
    ]);
    if (store.get().history !== h) continue;
    const doc: Doc = {
      ...followed.doc,
      pitchEdits: moved.pitchEdits,
      pulseEdits: moved.pulseEdits,
      ...(step.kind === "formants" ? { formantEdit: null } : {}),
      // The new voice was made from the corrected contour, and its pulses are others.
      ...(step.kind === "manipulation" ? { pitchPoints: null, durationPoints: [], pitchEdits: null, pulseEdits: null } : {}),
      ...next,
    };
    // One channel has no number.
    if (info.channels === 1) doc.channel = null;
    const said = [notice, lossNotice(followed.lost, h.present.tiers.map((t) => t.name))];
    // Mostly frames right beside a cut, whose candidates are others now.
    const kept = await fit.pitch(analysed.id, doc).catch(() => null);
    if (kept?.lost.length) said.push(`${kept.lost.length} of ${doc.pitchEdits!.corrections.length} corrected frames could not be kept.`);
    if (store.get().history !== h) continue;
    const words = said.filter(Boolean).join(" ");
    store.set({
      recording: { ...now, info, analysed },
      history: change(h, doc),
      selection: followed.selection,
      view: refitted(view, info.duration),
      focus: doc.tiers.length ? { tier: Math.min(store.get().focus?.tier ?? 0, doc.tiers.length - 1), item: -1, mark: null } : null,
      editingLabel: false,
      point: null,
      notice: words || null,
      offerUndo: words !== "",
    });
    closeOld(now, { info, analysed });
    return;
  }
}

/** What Edit has changed and not yet made part of the sound: formants first, then pitch and duration, as they are heard. */
async function pending({ recording, history }: State): Promise<EditStep | null> {
  const d = history?.present;
  if (!recording || !d) return null;
  const { formantEdit, pitchPoints, durationPoints } = d;
  if (formantEdit) return { kind: "formants", ...formantEdit };
  if (!pitchPoints && !durationPoints.length) return null;
  // Of one channel, if one is analysed; the result is mono in any case.
  if (d.channel !== null && recording.info.channels > 1) return { kind: "extractChannel", channel: d.channel };
  const { id } = recording.analysed;
  return {
    kind: "manipulation",
    settings: contourSettings(d),
    edits: (await fit.pitch(id, d))?.edits ?? null,
    pitch: pitchPoints ?? (await pitchPointsOf(id, d)),
    duration: durationPoints,
  };
}

/** Documents in which it was said that pending changes become steps. */
const told = new Set<string>();

/** Makes the changes of Edit steps on the sound, so that the next one is done on what is heard. Returns what to say. */
async function settle(): Promise<string> {
  let some = false;
  for (;;) {
    const step = await pending(store.get());
    if (!step) break;
    some = true;
    await apply(() => ({ step }), "");
  }
  const { key } = store.get().recording ?? {};
  if (!some || key === undefined || told.has(key)) return "";
  told.add(key);
  return "What was changed under Pitch and duration or Formants is now part of the sound.";
}

/** The changes of Edit become part of the sound. */
export const applyEdits = (): Promise<void> => inTurn(async () => void (await settle()));

/** `f` with the sound as it is heard. */
export const settled = <T>(f: () => Promise<T>): Promise<T> => inTurn(async () => (await settle(), f()));

/**
 * Does a step on the sound as it is then, and says what it cost. `make` gets the state of that moment, and gives
 * null if there is nothing to do.
 */
export const doStep = (make: Make, notice = ""): Promise<void> =>
  inTurn(async () => {
    const first = await settle();
    await apply(make, [first, notice].filter(Boolean).join(" "));
  });

/** Another channel is analysed. */
export const analyseChannel = (channel: number | null): void =>
  goInHistory((h) => change(h, { ...h.present, channel }), (h) => store.set({ history: h }));

/** Undo and redo over a step on the sound. `go` moves in the history; `show` is what they do besides. */
export function goInHistory(go: (h: History<Doc>) => History<Doc>, show: (h: History<Doc>) => void): void {
  const { history, recording } = store.get();
  if (!history || !recording) return;
  const next = go(history);
  if (next === history) return;
  if (!changing() && sameSound(next.present, history.present)) return show(next);
  void inTurn(async () => {
    for (;;) {
      const { history: h, recording: r } = store.get();
      if (!h || !r) return;
      const target = go(h);
      if (sameSound(target.present, h.present)) return show(target);
      const { info, analysed } = await soundOf(r, target.present, target.present.sound === h.present.sound ? r.info : undefined);
      const now = store.get();
      if (now.recording?.key !== r.key) return;
      if (now.history !== h) continue;
      const clamp = (s: Range | null) => s && { from: Math.min(s.from, info.duration), to: Math.min(s.to, info.duration) };
      store.set({ recording: { ...now.recording, info, analysed }, view: refitted(now.view, info.duration), selection: clamp(now.selection) });
      show(target);
      closeOld(now.recording, { info, analysed });
      return;
    }
  }).catch((e) => store.set({ error: e instanceof Error ? e.message : String(e) }));
}
