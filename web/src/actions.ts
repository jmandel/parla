// Everything the user can do. Components call these; nothing else changes the store.
import { engine, messageOf } from "./engine-instance";
import { type AnnotationTier, type FormantSettings, type RecordingInfo, SupersededError, type TierPoint } from "./engine/types";
import { claim } from "./claim";
import { type Doc, complete, newDoc } from "./doc/doc";
import { change, endGesture, redo as redoHistory, startHistory, undo as undoHistory } from "./doc/history";
import { editedGrid } from "./doc/formants";
import { toResultTime } from "./doc/points";
import { fromCodes, mapLabels } from "./labels/codes";
import * as tiers from "./doc/tiers";
import { lastCrash, opened, opening as markOpening } from "./opening";
import { closeSources, goInHistory, soundOf } from "./sound/change";
import { contourSettings, fit, pitchPointsOf } from "./sound/fit";
import * as player from "./audio/player";
import { type StoredAudio, audioKey, forget, listRecents, loadAudio, loadWork, saveAudio, saveWork, trim } from "./storage";
import { type Layer, type Mode, type Origin, type Recording, type SampleEntry, type State, type TierFocus, store } from "./store";
import { type Range, type View, clampRange, reveal, scrollBy, wholeView, zoomAt, zoomToRange } from "./view/timeline";

const { get, set } = store;

export const report = (e: unknown) => set({ error: messageOf(e), busy: null });
export const notify = (notice: string) => set({ notice, offerUndo: false });
export const dismiss = () => set({ error: null, notice: null, offerUndo: false });

// ---- Documents

export function edit(f: (d: Doc) => Doc, gesture: string | null = null): void {
  const h = get().history;
  if (h) set({ history: change(h, f(h.present), gesture) });
}
export const editTiers = (f: (t: AnnotationTier[]) => AnnotationTier[], gesture: string | null = null) =>
  edit((d) => {
    const next = f(d.tiers);
    return next === d.tiers ? d : { ...d, tiers: next };
  }, gesture);
export const finishGesture = () => set((s) => (s.history ? { history: endGesture(s.history) } : {}));

/** After undo and redo the selected item may no longer exist. */
function validFocus(f: TierFocus | null, d: Doc): TierFocus | null {
  if (!f || !d.tiers.length) return null;
  const tier = Math.min(f.tier, d.tiers.length - 1);
  const item = Math.min(f.item, tiers.itemCount(d.tiers[tier]!) - 1);
  const mark = f.mark !== null && f.mark < tiers.marks(d.tiers[tier]!).length ? f.mark : null;
  return { tier, item, mark };
}
const step = (f: typeof undoHistory<Doc>) =>
  goInHistory(f, (next) => set({ history: next, focus: validFocus(get().focus, next.present), editingLabel: false, point: null, notice: null, offerUndo: false }));
export const undo = () => step(undoHistory);
export const redo = () => step(redoHistory);

// ---- Opening and saving

const isTextGrid = (f: File) => /\.textgrid$/i.test(f.name);

/** Makes the first document of a recording that is not stored yet. */
type Prepare = (d: Doc, duration: number) => Doc;

/** Shows a recording with the work that is stored for it. Returns its key. */
async function show(
  audio: StoredAudio,
  named: string | Promise<string>,
  name: string,
  origin?: Origin,
  prepare: Prepare = (d) => d,
): Promise<string> {
  stopPlaying();
  const defaults = get().defaults ?? (await engine.defaults());
  const stored = Promise.resolve(named).then(async (key) => ({ key, work: await loadWork(key).catch(() => undefined) }));
  // The engine takes ownership of what it gets, so it gets a copy.
  const first: RecordingInfo =
    audio.type === "file"
      ? await engine.open(audio.bytes.slice(0))
      : await engine.openSamples(audio.channels.map((c) => c.slice()), audio.sampleRate);
  const { key, work } = await stored;
  markOpening(key);
  const previous = get().recording;
  const fresh = newDoc(defaults);
  const doc = work ? complete(work.doc, fresh) : prepare(fresh, first.duration);
  const past = (work?.past ?? []).map((d) => complete(d, fresh));
  closeSources();
  const { info, analysed } = await soundOf({ key, opened: first }, doc);
  set({
    defaults,
    recording: { info, analysed, opened: first, key, name, origin },
    history: { ...startHistory(doc), past },
    view: work?.view.duration === info.duration ? work.view : wholeView(info.duration),
    selection: work?.selection ?? null,
    focus: doc.tiers.length ? { tier: 0, item: -1, mark: null } : null,
    editingLabel: false,
    mode: get().mode === "batch" ? "analyze" : get().mode,
    busy: null,
    error: null,
    notice: null,
    crashedWith: null,
    medianPitch: null,
    heard: null,
  });
  if (previous) closeAll(previous);
  void claim(key).then((alone) => {
    if (!alone && get().recording?.key === key) notify("This recording is also open in another tab. Annotate it in one of them only: the last change in either replaces the work of the other.");
  });
  // The address of the page opens what it shows.
  if (origin) globalThis.history.replaceState(null, "", `#sample=${origin.sample}`);
  else clearLink();
  return key;
}

/** The result of the steps is another recording than the opened one. */
const closeAll = ({ info, analysed, opened }: Recording) => new Set([info.id, analysed.id, opened.id]).forEach((id) => void engine.close(id).catch(() => {}));

export const clearLink = () => location.hash && globalThis.history.replaceState(null, "", location.pathname + location.search);

async function openAudio(audio: StoredAudio, name: string, origin?: Origin, prepare?: Prepare): Promise<void> {
  // Naming the audio and opening it take about as long; neither needs the other.
  const key = await show(audio, audioKey(audio), name, origin, prepare);
  try {
    await saveAudio(key, audio);
    await saveNow();
    await trim();
    set({ recents: await listRecents() });
  } catch (e) {
    set({ notice: `This recording is open but could not be saved in the browser: ${messageOf(e)}` });
  }
}

async function openTextGrid(file: File): Promise<void> {
  const { recording } = get();
  if (!recording) throw new Error("Open the recording first, then its TextGrid.");
  const grid = await engine.parseTextGrid(await file.arrayBuffer());
  const { tiers: added, difference } = tiers.fitTiers(grid, recording.info.duration);
  editTiers((t) => [...t, ...added]);
  const first = get().history!.present.tiers.length - added.length;
  // A step of its own, so that Undo shows what is in the file.
  const symbols = mapLabels(added, fromCodes);
  if (symbols.changed) editTiers((t) => [...t.slice(0, first), ...symbols.tiers]);
  set({
    focus: added.length ? { tier: first, item: -1, mark: null } : get().focus,
    notice: [
      difference ? `The TextGrid lasts ${Math.abs(difference).toFixed(3)} s ${difference > 0 ? "longer" : "shorter"} than the recording. Its tiers were fitted to the recording.` : "",
      symbols.changed ? `Praat’s codes in ${symbols.changed === 1 ? "1 label were" : `${symbols.changed} labels were`} read as symbols. Export can write the codes again.` : "",
    ].filter(Boolean).join(" ") || null,
  });
}

/** One recording opens; TextGrids go to the open recording; several recordings go to Batch. */
export async function openFiles(files: Iterable<File>): Promise<void> {
  const all = [...files];
  const audio = all.filter((f) => !isTextGrid(f));
  if (audio.length > 1) {
    const { addFiles } = await import("./batch");
    set({ mode: "batch" });
    return addFiles(all);
  }
  try {
    if (audio[0]) {
      set({ busy: `Opening ${audio[0].name}…`, error: null });
      await openAudio({ type: "file", bytes: await audio[0].arrayBuffer() }, audio[0].name);
    }
    for (const f of all.filter(isTextGrid)) await openTextGrid(f);
    if (audio[0]) await wordsOfNewFile();
  } catch (e) {
    report(e);
  }
}

/** Longer files get their words only when somebody asks, in seconds. */
const SHORT = 300;

/** A file without labels is treated as what was just recorded here: phones offer their own recorder for opening a file. */
async function wordsOfNewFile(): Promise<void> {
  const { recording, history, autoWords } = get();
  if (!autoWords || !recording || recording.info.duration > SHORT || history?.present.tiers.length) return;
  (await import("./words/words")).openWords();
}

export async function showSample({ id, natural, source, licence }: SampleEntry, file: File, prepare: Prepare): Promise<void> {
  await openAudio({ type: "file", bytes: await file.arrayBuffer() }, file.name, { sample: id, natural, source, licence }, prepare);
}

/** A recording that the app made itself. */
export const openSamples = (channels: Float32Array[], sampleRate: number, name: string): Promise<void> =>
  openAudio({ type: "samples", channels, sampleRate }, name);

/** A file with labels and settings that are known already. If it was open before, that work comes back instead. */
export async function openLabelled(file: File, tierList: AnnotationTier[], formant: FormantSettings | null): Promise<void> {
  await openAudio({ type: "file", bytes: await file.arrayBuffer() }, file.name, undefined, (d, duration) => ({
    ...d,
    tiers: tiers.fitTiers({ xmin: 0, xmax: duration, tiers: tierList }, duration).tiers,
    settings: { ...d.settings, formant: formant ?? d.settings.formant },
    speakerChosen: formant !== null,
  }));
}

export async function openMicrophone(samples: Float32Array, sampleRate: number): Promise<void> {
  try {
    if (!samples.length) throw new Error("Nothing was recorded.");
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const stamp = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}.${pad(now.getMinutes())}.${pad(now.getSeconds())}`;
    await openAudio({ type: "samples", channels: [samples], sampleRate }, `recording ${stamp}.wav`);
  } catch (e) {
    report(e);
  }
}

export async function openRecent(key: string): Promise<void> {
  markOpening(key);
  try {
    const [audio, work] = await Promise.all([loadAudio(key), loadWork(key)]);
    if (!audio || !work) throw new Error("This recording is no longer stored in the browser.");
    set({ busy: `Opening ${work.name}…`, error: null });
    await show(audio, key, work.name, work.origin);
    await saveNow();
    set({ recents: await listRecents() });
  } catch (e) {
    opened();
    report(e);
  }
}

/** An empty name changes nothing. */
export function rename(name: string): void {
  const { recording } = get();
  set({ renaming: false, ...(recording && name ? { recording: { ...recording, name } } : {}) });
  saveNow()
    .then(listRecents)
    .then((recents) => set({ recents }), () => {});
}

export async function forgetRecent(key: string): Promise<void> {
  await forget(key).catch(report);
  if (get().crashedWith?.key === key) set({ crashedWith: null });
  if (get().recording?.key === key) {
    stopPlaying();
    closeAll(get().recording!);
    closeSources();
    set({ recording: null, history: null, selection: null, focus: null });
  }
  set({ recents: await listRecents().catch(() => []) });
}

async function saveNow(): Promise<void> {
  const { recording, history, view, selection } = get();
  if (!recording || !history) return;
  const { key, name, origin, info } = recording;
  await saveWork({ key, name, origin, duration: info.duration, opened: Date.now(), doc: history.present, past: history.past, view, selection }, () =>
    notify("The browser has little room left, so only the last changes can be undone after a reload."));
}

function autosave(): void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const save = () => {
    clearTimeout(timer);
    timer = undefined;
    saveNow().catch((e) => set({ notice: `Your work could not be saved in the browser: ${messageOf(e)}` }));
  };
  store.subscribe((s, before) => {
    if (!s.recording || s.recording !== before.recording) return;
    if (s.history?.present === before.history?.present && s.view === before.view && s.selection === before.selection) return;
    clearTimeout(timer);
    timer = setTimeout(save, 400);
  });
  addEventListener("pagehide", () => timer !== undefined && save());
}

const PREFERENCES = ["layers", "unit", "spectrumOpen", "spectrumType", "morePitch", "moreSpectrum", "moreFormants", "moreVoice", "settingsOpen", "input", "wordLanguage", "praatSilence", "aligner", "autoWords"] as const;

function preferences(): void {
  try {
    const kept = JSON.parse(localStorage.getItem("parla") ?? "{}");
    // It was a question first, and null meant that nobody had answered.
    set({ ...kept, autoWords: kept.autoWords !== false });
  } catch {
    // Unreadable preferences: start with the standard ones.
  }
  store.subscribe((s, before) => {
    if (PREFERENCES.every((k) => s[k] === before[k])) return;
    try {
      localStorage.setItem("parla", JSON.stringify(Object.fromEntries(PREFERENCES.map((k) => [k, s[k]]))));
    } catch {
      // Storage is unavailable; preferences last for this visit.
    }
  });
}

/** Loads the engine's defaults and the recording of the last visit. */
export async function start(): Promise<void> {
  preferences();
  autosave();
  const defaults = engine.defaults().then((d) => set({ defaults: d }));
  const recents = await listRecents().catch(() => []);
  set({ recents });
  const samples = await import("./samples");
  void samples.loadSamples().then((list) => set({ samples: list }), () => {});
  const linked = samples.linkedSample();
  const place = samples.linkedPlace();
  // "Record yourself" on the start page. Other browsers let a page listen only after a tap on it, so there Record waits to be pressed.
  const recording = location.hash === "#record";
  if (recording) {
    clearLink();
    set({ microphone: "MediaStreamTrackProcessor" in globalThis });
  }
  addEventListener("hashchange", () => {
    const id = samples.linkedSample();
    if (id && id !== get().recording?.origin?.sample) void samples.openSample(id, samples.linkedPlace());
  });
  const crashedWith = recents.find((r) => r.key === lastCrash());
  if (crashedWith) {
    clearLink();
    set({ crashedWith });
  } else if (linked) await samples.openSample(linked, place);
  else if (recents[0] && !recording) await openRecent(recents[0].key);
  await defaults.catch(report);
}

// ---- View and selection

export const setMode = (mode: Mode) => {
  stopPlaying();
  set({ mode, editingLabel: false, point: null });
};
export const setEditing = (editing: State["editing"]) => {
  stopPlaying();
  set({ editing, point: null });
};
export const setView = (view: View) => set({ view });
export const zoom = (factor: number, at?: number) =>
  set(({ view, selection }) => {
    const middle = selection && (selection.from + selection.to) / 2;
    const visible = middle !== null && middle >= view.from && middle <= view.to;
    return { view: zoomAt(view, factor, at ?? (visible ? middle : (view.from + view.to) / 2)) };
  });
export const scroll = (seconds: number) => set((s) => ({ view: scrollBy(s.view, seconds) }));
export const showAll = () => set((s) => ({ view: wholeView(s.view.duration) }));
export const showSelection = () =>
  set((s) => (s.selection && s.selection.to > s.selection.from ? { view: zoomToRange(s.view, s.selection) } : {}));

/** The current item of the current tier follows the selection. */
export const select = (r: Range | null) =>
  set((s) => {
    const selection = r && clampRange(r, s.view.duration);
    const tier = s.focus && s.history?.present.tiers[s.focus.tier];
    if (!tier) return { selection };
    const at = selection?.from ?? -1;
    const item = !selection ? -1 : tier.type === "intervals" ? tiers.itemAt(tier, at) : tier.points.findIndex((p) => p.time === at);
    return { selection, focus: { tier: s.focus!.tier, item, mark: null } };
  });

/** Escape: stop, or else deselect. */
export function escape(): void {
  if (get().playing) return stopPlaying();
  select(null);
  dismiss();
}
/** Select and scroll so that `follow` is visible. */
export const selectAndShow = (r: Range, follow: number) => {
  select(r);
  set((s) => ({ view: reveal(s.view, Math.min(Math.max(follow, 0), s.view.duration)) }));
};
export const toggleLayer = (l: Layer) => set((s) => ({ layers: { ...s.layers, [l]: !s.layers[l] } }));

// ---- Annotation

const tierList = () => get().history?.present.tiers ?? [];

export function addTier(type: AnnotationTier["type"]): void {
  const { recording, focus } = get();
  if (!recording) return;
  const list = tierList();
  const at = focus ? focus.tier + 1 : list.length;
  editTiers((t) => tiers.insertTier(t, at, tiers.newTier(type, tiers.freeName(t), recording.info.duration)));
  set({ focus: { tier: at, item: type === "intervals" ? 0 : -1, mark: null } });
}

export const nameTier = (i: number, name: string) =>
  edit((d) => {
    const next = tiers.renameTier(d.tiers, i, name);
    if (next === d.tiers) return d;
    const old = d.tiers[i]!.name;
    const words = d.words && { words: d.words.words === old ? name : d.words.words, phones: d.words.phones === old ? name : d.words.phones };
    return { ...d, tiers: next, words };
  });

export function deleteTier(i: number): void {
  editTiers((t) => tiers.removeTier(t, i));
  set({ focus: tierList().length ? { tier: Math.max(0, i - 1), item: 0, mark: null } : null });
}

/** A change of whole tiers, after which this one is the current. */
export function changeTiers(f: (t: AnnotationTier[]) => AnnotationTier[], current: number): void {
  const before = tierList();
  editTiers(f);
  if (tierList() !== before) set({ focus: { tier: current, item: -1, mark: null } });
}

export function shiftTier(i: number, by: -1 | 1): void {
  const before = tierList();
  editTiers((t) => tiers.moveTier(t, i, i + by));
  if (tierList() !== before) set((s) => ({ focus: s.focus && { ...s.focus, tier: i + by } }));
}

/** Enter: a boundary at the cursor, or around the selection. The first one makes an interval tier. */
export function addBoundary(): void {
  const { selection } = get();
  if (!selection) return set({ notice: "Place the cursor or select a part first." });
  if (!tierList().length) addTier("intervals");
  const tier = get().focus?.tier ?? 0;
  editTiers((t) => tiers.addMark(t, tier, selection));
  const t = tierList()[tier]!;
  const middle = (selection.from + selection.to) / 2;
  const item = t.type === "points" ? tiers.itemAt(t, selection.from) : tiers.itemAt(t, middle);
  // A new interval or point needs a label; a single boundary is often followed by another one.
  set({ focus: { tier, item, mark: null }, editingLabel: t.type === "points" || selection.to > selection.from });
}

/** The boundary or point that Delete removes: the one clicked last, or the one at the cursor. */
export function targetMark(s: State): number | null {
  const tier = s.focus && s.history?.present.tiers[s.focus.tier];
  if (!tier) return null;
  if (s.focus!.mark !== null) return s.focus!.mark;
  if (!s.selection || s.selection.from !== s.selection.to) return null;
  const i = tiers.marks(tier).indexOf(s.selection.from);
  return i < 0 ? null : i;
}

export function removeBoundary(): void {
  const { focus } = get();
  const mark = targetMark(get());
  if (!focus || mark === null) return;
  editTiers((t) => tiers.removeMark(t, focus.tier, mark));
  const t = tierList()[focus.tier];
  set({ focus: t ? { ...focus, item: Math.min(focus.item, tiers.itemCount(t) - 1), mark: null } : null });
}

export function focusItem(tier: number, item: number, mark: number | null = null): void {
  const t = tierList()[tier];
  const range = t && tiers.itemRange(t, item);
  if (range) selectAndShow(range, range.from);
  set({ focus: { tier, item, mark: t?.type === "points" ? item : mark }, editingLabel: false });
}

/** The next or previous interval or point. False when there is none, so that Tab can leave the tiers. */
export function nextItem(by: 1 | -1): boolean {
  const { focus } = get();
  const t = focus && tierList()[focus.tier];
  if (!t) return false;
  const item = focus.item + by;
  if (item < 0 || item >= tiers.itemCount(t)) return false;
  focusItem(focus.tier, item);
  return true;
}

export const editLabel = () => {
  const { focus } = get();
  const t = focus && tierList()[focus.tier];
  if (t && focus.item >= 0 && focus.item < tiers.itemCount(t)) set({ editingLabel: true });
};

// ---- Playback

export function stopPlaying(): void {
  player.stop();
  if (get().playing) set({ playing: null });
}

type Played = "original" | "result" | "source";

async function playSamples(info: RecordingInfo, r: Range, what: Played): Promise<void> {
  const all = await engine.samples(info.id, r.from, r.to);
  const { heard } = get();
  const channels = heard !== null && all[heard] ? [all[heard]] : all;
  set({ playing: { what, from: r.from } });
  await player.play(channels, info.sampleRate, () => set({ playing: null }));
}

/** The selection, from the cursor to the end, or everything. */
function playRange(): Range {
  const { selection, recording } = get();
  const end = recording!.info.duration;
  if (!selection) return { from: 0, to: end };
  if (selection.to > selection.from) return selection;
  return { from: selection.from < end ? selection.from : 0, to: end };
}

export async function play(what: Played = "original"): Promise<void> {
  if (!get().recording) return;
  // Where the sound is edited, there is one sound: with everything that was changed.
  if (what === "original" && get().mode === "edit" && get().editing === "sound") what = "result";
  stopPlaying();
  try {
    const r = playRange();
    if (what !== "result") return await playSamples(what === "source" ? await voiceSource() : get().recording!.info, r, what);
    const { durationPoints } = get().history!.present;
    const info = await result();
    if (get().history!.present.formantEdit) await warnIfLoud(info);
    const [from, to] = [toResultTime(durationPoints, r.from), toResultTime(durationPoints, r.to)];
    await playSamples(info, { from, to: Math.min(to, info.duration) }, what);
  } catch (e) {
    if (e instanceof SupersededError) return;
    set({ playing: null });
    report(e);
  }
}

/** The edited pitch points; before any edit, those of the recording itself. */
export async function pitchPointsNow(): Promise<TierPoint[]> {
  const { recording, history, points } = get();
  const { pitchPoints } = history!.present;
  if (pitchPoints) return pitchPoints;
  if (points.value && !points.pending) return points.value;
  return pitchPointsOf(recording!.analysed.id, history!.present, "playback");
}

/** A recording computed from others, made again only when something it depends on has changed. */
class Made {
  private latest: { on: unknown[]; info: Promise<RecordingInfo> } | null = null;
  async get(on: unknown[], make: () => Promise<RecordingInfo>): Promise<RecordingInfo> {
    const old = this.latest;
    if (old?.on.every((x, i) => x === on[i])) return old.info;
    const mine = { on, info: make() };
    this.latest = mine;
    void old?.info.then((i) => engine.close(i.id)).catch(() => {});
    try {
      return await mine.info;
    } catch (e) {
      if (this.latest === mine) this.latest = null;
      throw e;
    }
  }
}
const source = new Made();
/** The recording without its formants. */
export const voiceSource = (): Promise<RecordingInfo> => {
  const { recording, history } = get();
  const { lpc } = history!.present;
  return source.get([recording!.analysed.id, lpc], () => engine.voiceSource(recording!.analysed.id, lpc, "source"));
};

const withFormants = new Made();
const withPitch = new Made();

/** The recording with the edited formants, pitch and duration. */
export async function result(): Promise<RecordingInfo> {
  const { recording, history, editing } = get();
  const { info } = recording!;
  const doc = history!.present;
  const { pitchPoints, durationPoints, formantEdit } = doc;
  // Resynthesis by overlap-add changes the whole sound a little, so it is left out when only formants were moved.
  const overlap = pitchPoints !== null || durationPoints.length > 0 || (!formantEdit && editing === "pitch");
  const points = overlap ? await pitchPointsNow() : null;
  const base = !formantEdit ? info : await withFormants.get([info.id, formantEdit], async () => {
    const grid = await engine.formantGrid(info.id, formantEdit.settings, "playback");
    return engine.changeFormants(info.id, grid, editedGrid(grid, formantEdit));
  });
  if (formantEdit) set({ changed: { id: base.id, edit: formantEdit } });
  if (!points) return base;
  // Pitch and duration are changed in what was analysed.
  const mono = formantEdit ? base : recording!.analysed;
  const settings = contourSettings(doc);
  return withPitch.get([mono.id, settings, doc.pitchEdits, points, durationPoints], async () =>
    // The corrections are fitted to what is resynthesised, which has other formants if these were moved.
    engine.resynthesise(mono.id, settings, points, durationPoints, undefined, (await fit.pitch(mono.id, doc))?.edits ?? null));
}

/** Moving formants can make a sound louder than full scale, where the loudspeaker and a WAV file cut it off. */
async function warnIfLoud(info: RecordingInfo): Promise<void> {
  const channels = await Promise.all(Array.from({ length: info.channels }, (_, c) => engine.peaks(info.id, c, 0, info.duration, 1, `loud ${c}`)));
  const peak = Math.max(...channels.flatMap((p) => [...p].map(Math.abs)));
  if (peak > 1) notify(`The result is ${(20 * Math.log10(peak)).toFixed(1)} dB louder than a WAV file can hold, so its peaks are cut off.`);
}
