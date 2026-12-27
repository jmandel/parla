// Labelling words and phones: the line of text above the tiers, and the tiers that follow it.
import { finishGesture, report } from "../actions";
import type { WordTiers } from "../doc/doc";
import { change } from "../doc/history";
import { insertTier, itemCount, newTier, uniqueName } from "../doc/tiers";
import { engine } from "../engine-instance";
import { alignDownload, type AlignProgress } from "../engine/align";
import { type AnnotationTier, type Interval, type IntervalTier, SupersededError } from "../engine/types";
import { Store, store } from "../store";
import type { Range } from "../view/timeline";
import { changedPiece, type Piece, pieces, splice, tokens } from "./realign";

export interface WordTools {
  /** The line is shown, though there are no words yet. */
  open: boolean;
  /** What the words belong to, until there are tiers: a selection; null = everything. */
  range: Range | null;
  busy: AlignProgress | null;
  /** Bytes that the next use loads; null = not known yet. */
  download: number | null;
}
export const words = new Store<WordTools>({ open: false, range: null, busy: null, download: null });

/** The two tiers, or null if somebody deleted or changed the kind of one. */
export function wordTiers(tiers: AnnotationTier[], names: WordTiers | null): { words: number; phones: number } | null {
  if (!names) return null;
  const find = (name: string) => tiers.findIndex((t) => t.name === name && t.type === "intervals");
  const at = { words: find(names.words), phones: find(names.phones) };
  return at.words < 0 || at.phones < 0 ? null : at;
}

const present = () => store.get().history!.present;

export async function knowDownload(): Promise<void> {
  words.set({ download: await alignDownload(store.get().wordLanguage).catch(() => null) });
}

export function openWords(): void {
  const { selection } = store.get();
  words.set({ open: true, range: selection && selection.to > selection.from ? selection : null });
  void knowDownload();
}

export function closeWords(): void {
  running?.abort();
  words.set({ open: false, range: null });
}

let running: AbortController | null = null;
export const stopAligning = () => running?.abort();

/** Words and phones for these stretches, one after the other. */
async function aligned(id: number, stretches: Piece[], signal: AbortSignal): Promise<{ piece: Piece; words: Interval[]; phones: Interval[] }[]> {
  const { wordLanguage: language, praatSilence } = store.get();
  const all = [];
  for (const piece of stretches) {
    if (!tokens(piece.text).length) {
      const silence = [{ start: piece.from, end: piece.to, text: "" }];
      all.push({ piece, words: silence, phones: silence });
      continue;
    }
    const r = await engine.align(id, piece.from, piece.to, piece.text, {
      language,
      separateSilence: !praatSilence,
      signal,
      progress: (busy) => running?.signal === signal && words.set({ busy }),
    });
    all.push({ piece, words: r.words.intervals, phones: r.phones.intervals });
  }
  return all;
}

/** Puts words and phones where the text was changed; makes the tiers if there are none. `heard`: with rough times, instead of a text. */
async function put(stretches: (tier: IntervalTier) => Piece[]): Promise<void> {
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
      finishGesture();
      store.set((s) => {
        const focus = at && s.focus && s.focus.item < itemCount(tiers[s.focus.tier] ?? empty) ? { ...s.focus, mark: null } : { tier: first, item: -1, mark: null };
        return { history: change(s.history!, { ...s.history!.present, tiers, words: names }, null), focus, editingLabel: false };
      });
      words.set({ range: null, download: 0 });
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
