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
}

/**
 * Heard words in pieces for the aligner, whose time and memory grow with the square of the duration: divided at the longest
 * pauses, until no piece lasts longer than `longest`. Together they cover everything from `from` to `to`.
 */
export function pieces(words: HeardWord[], from: number, to: number, longest = 12): Piece[] {
  if (!words.length) return [];
  let widest = 0;
  for (let i = 1; i < words.length; i++) {
    if (!widest || words[i]!.start - words[i - 1]!.end > words[widest]!.start - words[widest - 1]!.end) widest = i;
  }
  if (to - from <= longest || !widest) return [{ from, to, text: words.map((w) => w.text).join(" ") }];
  const middle = Math.min(Math.max((words[widest - 1]!.end + words[widest]!.start) / 2, from), to);
  return [...pieces(words.slice(0, widest), from, middle, longest), ...pieces(words.slice(widest), middle, to, longest)];
}
