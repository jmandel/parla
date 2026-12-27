// What has to be aligned again after the text of a tier of words was changed, and putting the result in its place.
import type { Interval, IntervalTier } from "../engine/types";

export const tokens = (text: string): string[] => text.split(/\s+/).filter(Boolean);

/** The words of a tier in one line. */
export const textOf = (tier: IntervalTier): string => tier.intervals.flatMap((v) => tokens(v.text)).join(" ");

export interface Piece {
  from: number;
  to: number;
  /** Empty: there are no words any more. */
  text: string;
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/**
 * The smallest stretch in which the words differ from `text`; null if they do not. Everything outside stays as it is, also what
 * somebody has moved by hand. A new word needs room, and a removed one leaves some: then the words beside it are aligned too.
 */
export function changedPiece(tier: IntervalTier, text: string): Piece | null {
  // One label can hold several words, such as "of a".
  const old = tier.intervals.filter((v) => v.text.trim()).map((v) => ({ start: v.start, end: v.end, words: tokens(v.text) }));
  const wanted = tokens(text);
  let [first, a] = [0, 0];
  for (; first < old.length; first++) {
    const { words } = old[first]!;
    if (!same(words, wanted.slice(a, a + words.length))) break;
    a += words.length;
  }
  let [last, b] = [old.length, wanted.length];
  for (; last > first; last--) {
    const { words } = old[last - 1]!;
    if (b - words.length < a || !same(words, wanted.slice(b - words.length, b))) break;
    b -= words.length;
  }
  if (first === last && a === b) return null;
  let [open, close] = [false, false];
  if (first === last || a === b) {
    if (first > 0) a -= old[--first]!.words.length;
    else open = true;
    if (last < old.length) b += old[last++]!.words.length;
    else close = true;
  }
  return {
    from: open ? tier.intervals[0]!.start : old[first]!.start,
    to: close ? tier.intervals.at(-1)!.end : old[last - 1]!.end,
    text: wanted.slice(a, b).join(" "),
  };
}

/** The tier with other intervals between `from` and `to`. Those must fill the stretch. */
export function splice(tier: IntervalTier, from: number, to: number, intervals: Interval[]): IntervalTier {
  const before = tier.intervals.filter((v) => v.start < from).map((v) => ({ ...v, end: Math.min(v.end, from) }));
  const after = tier.intervals.filter((v) => v.end > to).map((v) => ({ ...v, start: Math.max(v.start, to) }));
  const all: Interval[] = [];
  for (const v of [...before, ...intervals.map((v, i) => ({ ...v, start: i ? v.start : from, end: i < intervals.length - 1 ? v.end : to })), ...after]) {
    const previous = all.at(-1);
    // Silence beside silence is one silence.
    if (previous && !previous.text && !v.text) previous.end = v.end;
    else all.push({ ...v });
  }
  return { ...tier, intervals: all };
}

export interface HeardWord {
  text: string;
  start: number;
  end: number;
  sure?: boolean;
}

/** The labels that hold a word that was not surely heard. Both are the same words in the same order; one label can hold several. */
export function unsureLabels(heard: HeardWord[], labels: Interval[]): { text: string; time: number }[] {
  const flat = heard.flatMap((w) => tokens(w.text).map((text) => ({ text, sure: w.sure !== false })));
  let at = 0;
  return labels.filter((v) => v.text.trim()).flatMap((v) => {
    const mine = flat.slice(at, (at += tokens(v.text).length));
    return mine.some((w) => !w.sure) ? [{ text: v.text, time: (v.start + v.end) / 2 }] : [];
  });
}

export const isUnsure = (unsure: { text: string; time: number }[] | undefined, v: Interval): boolean =>
  !!unsure?.some((u) => u.text === v.text && u.time > v.start && u.time < v.end);

/** A gap between two words that lasts this long is a pause, in seconds. Shorter ones can be the closure of a stop. */
export const PAUSE = 0.3;

/**
 * The rough times of heard words, corrected by the silences in the sound. Speech-to-text can give a word the whole silence before it:
 * of each word only its longest part with sound counts. One that lies in a silence altogether goes to the nearer end of that.
 */
export function outsideSilences(words: HeardWord[], silences: { start: number; end: number }[]): HeardWord[] {
  let last = -Infinity;
  return words.map((w) => {
    let parts = [{ start: w.start, end: w.end }];
    for (const s of silences) parts = parts.flatMap((p) => [{ start: p.start, end: Math.min(p.end, s.start) }, { start: Math.max(p.start, s.end), end: p.end }].filter((q) => q.end > q.start));
    let best = parts.reduce<{ start: number; end: number } | null>((a, p) => (a && a.end - a.start >= p.end - p.start ? a : p), null);
    if (!best) {
      const middle = (w.start + w.end) / 2;
      const s = silences.find((v) => v.start <= middle && middle <= v.end);
      const edge = !s ? middle : middle - s.start < s.end - middle ? s.start : s.end;
      best = { start: edge, end: edge };
    }
    // They stay in their order.
    const start = Math.max(best.start, last);
    last = start;
    return { ...w, start, end: Math.max(best.end, start) };
  });
}

/**
 * Heard words in pieces for the aligner: one for each stretch between pauses, so that a pause belongs to no word. Its time and
 * memory grow with the square of the duration: a stretch without pauses that lasts longer than `longest` is divided at its longest
 * gap. Together the pieces cover everything from `from` to `to`.
 */
export function pieces(words: HeardWord[], from: number, to: number, longest = 12): Piece[] {
  if (!words.length) return [];
  const gap = (i: number) => words[i]!.start - words[i - 1]!.end;
  let widest = 0;
  for (let i = 1; i < words.length; i++) if (!widest || gap(i) > gap(widest)) widest = i;
  const spoken = words.at(-1)!.end - words[0]!.start;
  if (!widest || (gap(widest) < PAUSE && spoken <= longest)) return [{ from, to, text: words.map((w) => w.text).join(" ") }];
  const middle = Math.min(Math.max((words[widest - 1]!.end + words[widest]!.start) / 2, from), to);
  return [...pieces(words.slice(0, widest), from, middle, longest), ...pieces(words.slice(widest), middle, to, longest)];
}

/** The interval that holds the word at a place in the line of text; -1 between two words. */
export function intervalAt(tier: IntervalTier, text: string, place: number): number {
  const before = text.slice(0, place);
  const inside = /\S$/.test(before) || /^\S/.test(text.slice(place));
  if (!inside) return -1;
  const wanted = tokens(before).length - (/\S$/.test(before) ? 1 : 0);
  let count = 0;
  return tier.intervals.findIndex((v) => (count += tokens(v.text).length) > wanted);
}
