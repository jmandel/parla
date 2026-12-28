// Labelling words and phones: the line of text above the tiers, and the tiers that follow it.
import { edit, finishGesture, focusItem, notify, report } from "../actions";
import type { Doc, WordTiers } from "../doc/doc";
import { change } from "../doc/history";
import { insertTier, itemCount, newTier, uniqueName } from "../doc/tiers";
import { engine } from "../engine-instance";
import { alignDownload, type AlignProgress } from "../engine/align";
import { MFA_LANGUAGES, mfaDownload, NoAlignment } from "../engine/mfa";
import { TRANSCRIBE_LANGUAGES, type TranscribeProgress, transcribeDownload } from "../engine/transcribe";
import { type AnnotationTier, type Interval, type IntervalTier, SupersededError } from "../engine/types";
import { Store, store } from "../store";
import { type Range, zoomToRange } from "../view/timeline";
import { changedPiece, isUnsure, type HeardWord, outsideSilences, PAUSE, type Piece, pieces, splice, tokens, unsureLabels } from "./realign";

export interface WordTools {
  /** The line is shown, though there are no words yet. */
  open: boolean;
  /** What the words belong to, until there are tiers: a selection; null = everything. */
  range: Range | null;
  busy: AlignProgress | TranscribeProgress | null;
  /** Bytes that the next use loads; null = not known yet. */
  download: number | null;
  /** The same for finding words; also null for a language in which they cannot be found. */
  findDownload: number | null;
  /** The recording was searched, and there were none. */
  none: boolean;
  /** Words that the dictionary of the Montreal Forced Aligner lacks, with sounds that are a guess; of the last alignment. */
  guessed: { text: string; time: number }[];
}
export const words = new Store<WordTools>({ open: false, range: null, busy: null, download: null, findDownload: null, none: false, guessed: [] });

/** The two tiers, or null if somebody deleted or changed the kind of one. */
export function wordTiers(tiers: AnnotationTier[], names: WordTiers | null): { words: number; phones: number } | null {
  if (!names) return null;
  const find = (name: string) => tiers.findIndex((t) => t.name === name && t.type === "intervals");
  const at = { words: find(names.words), phones: find(names.phones) };
  return at.words < 0 || at.phones < 0 ? null : at;
}

const present = () => store.get().history!.present;

/** The language for speech-to-text, or null if it has none: "gmw/en-US" is a kind of "en". */
const heardLanguage = (code: string): string | null => {
  const plain = code.split("/").at(-1)!.split("-")[0];
  return TRANSCRIBE_LANGUAGES.find((l) => l.code === plain)?.code ?? null;
};

/** The method of the Montreal Forced Aligner, unless Praat's is chosen or the language is another one. */
export const usesMfa = ({ aligner, wordLanguage } = store.get()): boolean => aligner === "mfa" && MFA_LANGUAGES.includes(wordLanguage);

export async function knowDownload(): Promise<void> {
  const { wordLanguage, aligner } = store.get();
  const heard = heardLanguage(wordLanguage);
  const [download, findDownload] = await Promise.all([(usesMfa() ? mfaDownload() : alignDownload(wordLanguage)).catch(() => null), heard ? transcribeDownload(heard).catch(() => null) : null]);
  if (store.get().wordLanguage === wordLanguage && store.get().aligner === aligner) words.set({ download, findDownload });
}

export function openWords(): void {
  const { selection } = store.get();
  words.set({ open: true, range: selection && selection.to > selection.from ? selection : null, none: false });
  void knowDownload().then(() => {
    if (store.get().autoWords && words.get().findDownload !== null) void findWords(true);
  });
}

/** While somebody is still speaking, so that the words are there soon after. */
export function prepareWords(): void {
  const { autoWords, wordLanguage } = store.get();
  const heard = heardLanguage(wordLanguage);
  // If it fails, the search says so.
  if (!autoWords || !heard) return;
  engine.prepareWords(heard, usesMfa() ? null : wordLanguage).catch(() => {});
  if (usesMfa()) engine.prepareMfa().catch(() => {});
}

export function closeWords(): void {
  running?.abort();
  words.set({ open: false, range: null });
}

/** A word of this share of the picture can be read, also on a phone. */
const READABLE = 0.18;

/** Selects a word in the recording, and comes closer if it is too narrow there to be read. */
export function showWord(tier: number, item: number): void {
  focusItem(tier, item);
  const { selection, view } = store.get();
  if (!selection) return;
  const share = (selection.to - selection.from) / (view.to - view.from);
  if (share < READABLE) store.set({ view: zoomToRange(view, selection, (1 / READABLE - 1) / 2) });
}

/** Somebody looked at this label and left it, or changed it: it is sure now. */
export function settle(tier: AnnotationTier, item: number): void {
  const { words: names } = present();
  if (tier.type !== "intervals" || tier.name !== names?.words) return;
  const { start, end } = tier.intervals[item]!;
  const unsure = names.unsure?.filter((u) => u.time < start || u.time > end);
  if (unsure && unsure.length < names.unsure!.length) edit((d) => ({ ...d, words: { ...names, unsure } }));
}

let running: AbortController | null = null;
export const stopAligning = () => running?.abort();

interface AlignedPiece {
  piece: Piece;
  words: Interval[];
  phones: Interval[];
  guessed?: WordTools["guessed"];
}

/** Words and phones for these stretches, one after the other. */
async function aligned(id: number, stretches: Piece[], signal: AbortSignal): Promise<AlignedPiece[]> {
  const { wordLanguage: language, praatSilence } = store.get();
  const all: AlignedPiece[] = [];
  const progress = (busy: AlignProgress) => running?.signal === signal && words.set({ busy });
  let mfa = usesMfa();
  for (const piece of stretches) {
    if (!tokens(piece.text).length) {
      const silence = [{ start: piece.from, end: piece.to, text: "" }];
      all.push({ piece, words: silence, phones: silence });
      continue;
    }
    if (mfa) {
      try {
        const r = await engine.alignMfa(id, piece.from, piece.to, piece.text, { signal, progress });
        all.push({ piece, words: r.words.intervals, phones: r.phones.intervals, guessed: r.unknown.map((u) => ({ text: u.text, time: (u.start + u.end) / 2 })) });
        continue;
      } catch (e) {
        if (e instanceof SupersededError) throw e;
        // Better boundaries by the other method than none. If that has no answer either, its reason is shown.
        if (e instanceof NoAlignment) notify("The Montreal Forced Aligner found no boundaries for a part of this text. There they were found with Praat’s method, which is less exact.");
        else {
          mfa = false;
          notify("The Montreal Forced Aligner could not be loaded. The boundaries were found with Praat’s method, which is less exact.");
        }
      }
    }
    const r = await engine.align(id, piece.from, piece.to, piece.text, { language, separateSilence: usesMfa() || !praatSilence, signal, progress });
    all.push({ piece, words: r.words.intervals, phones: r.phones.intervals });
  }
  return all;
}

/** Where there is nothing to hear for as long as a pause. */
async function silences(id: number): Promise<Interval[]> {
  const settings = { ...store.get().defaults!.silences, shortestSilence: PAUSE };
  const { intervals } = await engine.silences(id, settings);
  return intervals.filter((v) => v.text === settings.silentLabel);
}

/** Listens for the words, in the selection for which the line was opened or in everything, and labels them. */
export async function findWords(unasked = false): Promise<void> {
  const { recording, wordLanguage } = store.get();
  const language = heardLanguage(wordLanguage);
  if (!recording || !language) return;
  running?.abort();
  const mine = (running = new AbortController());
  const { from, to } = words.get().range ?? { from: 0, to: recording.info.duration };
  words.set({ busy: { step: "transcribe", done: 0 }, none: false });
  try {
    const found = await engine.transcribe(recording.analysed.id, from, to, {
      language,
      signal: mine.signal,
      progress: (busy) => running === mine && words.set({ busy }),
    });
    if (mine.signal.aborted || store.get().recording?.info !== recording.info) return;
    words.set({ findDownload: 0, none: !found.words.length });
    if (!found.words.length) return;
    const timed = outsideSilences(found.words, await silences(recording.analysed.id));
    if (!mine.signal.aborted) await put(() => pieces(timed, from, to), found.words, unasked);
  } catch (e) {
    if (!(e instanceof SupersededError)) report(e);
  } finally {
    if (running === mine) {
      running = null;
      words.set({ busy: null });
    }
  }
}

/** Puts words and phones where the text was changed; makes the tiers if there are none. */
async function put(stretches: (tier: IntervalTier) => Piece[], heard: HeardWord[] = [], unasked = false): Promise<void> {
  const { recording } = store.get();
  if (!recording) return;
  running?.abort();
  const mine = (running = new AbortController());
  const { key, info, analysed } = recording;
  try {
    for (;;) {
      const doc = present();
      const at = wordTiers(doc.tiers, doc.words);
      const empty = newTier("intervals", "", info.duration) as IntervalTier;
      const old = at ? (doc.tiers[at.words] as IntervalTier) : empty;
      const wanted = stretches(old);
      if (!wanted.length) return;
      words.set({ busy: { step: "align" } });
      const found = await aligned(analysed.id, wanted, mine.signal);
      const now = store.get();
      if (mine.signal.aborted || now.recording?.key !== key || now.recording.info !== info) return;
      // Somebody moved a boundary or undid something meanwhile: once more, with what is there now.
      if (present().tiers !== doc.tiers) continue;
      const into = (tier: IntervalTier, which: "words" | "phones") => found.reduce((t, f) => splice(t, f.piece.from, f.piece.to, f[which]), tier);
      let { tiers, words: names } = doc;
      let first = at?.words ?? tiers.length;
      if (at) {
        const phones = into(tiers[at.phones] as IntervalTier, "phones");
        tiers = tiers.map((t, i) => (i === at.words ? into(old, "words") : i === at.phones ? phones : t));
      } else {
        names = { words: uniqueName(tiers, "words"), phones: uniqueName(tiers, "phones") };
        tiers = insertTier(tiers, first, { ...into(empty, "words"), name: names.words });
        tiers = insertTier(tiers, first + 1, { ...into(empty, "phones"), name: names.phones });
      }
      const labels = (tiers.find((t) => t.name === names!.words) as IntervalTier).intervals;
      const kept = doc.words?.unsure?.filter((u) => labels.some((v) => isUnsure([u], v))) ?? [];
      names = { ...names!, unsure: heard.length ? unsureLabels(heard, found.flatMap((f) => f.words)) : kept };
      finishGesture();
      store.set((s) => {
        const focus = at && s.focus && s.focus.item < itemCount(tiers[s.focus.tier] ?? empty) ? { ...s.focus, mark: null } : { tier: first, item: -1, mark: null };
        // The first words fill the picture, without the silence around them, unless somebody has chosen what to see.
        const spoken = labels.filter((v) => v.text);
        const whole = s.view.from === 0 && s.view.to === s.view.duration;
        const view = !at && whole && spoken.length ? zoomToRange(s.view, { from: spoken[0]!.start, to: spoken.at(-1)!.end }, 0.03) : s.view;
        const labelledDoc = (d: Doc): Doc => ({ ...d, tiers, words: names });
        // Words that nobody asked for belong to the opening: Undo takes back what somebody did, and the words stay.
        const everywhere = (d: Doc) => (d.tiers === doc.tiers ? labelledDoc(d) : d);
        const h = s.history!;
        const history = unasked && !at ? { ...h, past: h.past.map(everywhere), present: labelledDoc(h.present), future: h.future.map(everywhere) } : change(h, labelledDoc(h.present), null);
        return { history, focus, view, editingLabel: false };
      });
      // Those outside the stretches stay as they were.
      const outside = at ? words.get().guessed.filter((g) => !found.some((f) => g.time >= f.piece.from && g.time <= f.piece.to)) : [];
      words.set({ range: null, download: 0, guessed: [...outside, ...found.flatMap((f) => f.guessed ?? [])] });
      return;
    }
  } catch (e) {
    if (!(e instanceof SupersededError)) report(e);
  } finally {
    if (running === mine) {
      running = null;
      words.set({ busy: null });
    }
  }
}

/** The line was changed. Only what differs is aligned again. */
export function setWords(text: string): Promise<void> {
  return put((tier) => {
    const { range } = words.get();
    if (range && !tier.intervals.some((v) => v.text.trim())) return tokens(text).length ? [{ ...range, text }] : [];
    const piece = changedPiece(tier, text);
    return piece ? [piece] : [];
  });
}

/** All words once more, from their text: with other settings, or to take back what was moved by hand. Divided at pauses. */
export function alignAgain(): Promise<void> {
  return put((tier) => {
    const spoken = tier.intervals.filter((v) => v.text.trim());
    return pieces(spoken, tier.intervals[0]!.start, tier.intervals.at(-1)!.end);
  });
}
