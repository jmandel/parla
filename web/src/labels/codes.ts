// Praat's backslash codes in labels: \sh is ʃ. Read and written as Praat's "Convert to Unicode" and "Convert to
// backslash trigraphs" do.
import type { AnnotationTier } from "../engine/types";
import { CODES } from "./codes.generated";

const SYMBOLS = new Map(CODES);
const NAMES = new Map(CODES.map(([code, symbol]) => [symbol, code]));

/** A backslash and two characters that are no code stay as they are. */
export const fromCodes = (text: string): string =>
  text.includes("\\") ? text.replace(/\\([ -~]{2})/g, (all, code: string) => SYMBOLS.get(code) ?? all) : text;

export const toCodes = (text: string): string => text.replace(/[^\x00-\x80]/gu, (c) => (NAMES.has(c) ? `\\${NAMES.get(c)}` : c));

export const codeOf = (symbol: string): string | null => (NAMES.has(symbol) ? `\\${NAMES.get(symbol)}` : null);

/** Every label changed by `f`, and how many are different then. The input itself, if none is. */
export function mapLabels(tiers: AnnotationTier[], f: (text: string) => string): { tiers: AnnotationTier[]; changed: number } {
  let changed = 0;
  const each = <T extends { text: string }>(items: T[]): T[] => {
    let own = items;
    items.forEach((item, i) => {
      const text = f(item.text);
      if (text === item.text) return;
      if (own === items) own = items.slice();
      own[i] = { ...item, text };
      changed++;
    });
    return own;
  };
  const next = tiers.map((t): AnnotationTier => {
    if (t.type === "points") {
      const points = each(t.points);
      return points === t.points ? t : { ...t, points };
    }
    const intervals = each(t.intervals);
    return intervals === t.intervals ? t : { ...t, intervals };
  });
  return changed ? { tiers: next, changed } : { tiers, changed };
}
