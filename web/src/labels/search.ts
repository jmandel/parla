// Finding, replacing and counting labels.
import { itemCount, itemText, tierItems } from "../doc/tiers";
import type { AnnotationTier } from "../engine/types";
import { mapLabels } from "./codes";

export type Match = "contains" | "whole" | "expression";
export interface Query {
  text: string;
  match: Match;
  /** Of one tier, by its number; null = all. */
  tier: number | null;
}
export interface Place {
  tier: number;
  item: number;
}

export class QueryError extends Error {}

/** Null: nothing is looked for. Whole labels are compared without spaces around them, and may be empty. */
function pattern({ text, match }: Query): RegExp | null {
  if (match === "expression") {
    if (!text) return null;
    try {
      return new RegExp(text, "gu");
    } catch {
      throw new QueryError("This is not a complete regular expression.");
    }
  }
  const plain = text.replace(/[\\^$.*+?()[\]{}|/-]/g, "\\$&");
  if (match === "whole") return new RegExp(`^\\s*${plain}\\s*$`, "gu");
  return text ? new RegExp(plain, "gu") : null;
}

const chosen = (tiers: AnnotationTier[], q: Query) => tiers.map((t, i) => (q.tier === null || q.tier === i ? t : null));

export function find(tiers: AnnotationTier[], q: Query): Place[] {
  const p = pattern(q);
  if (!p) return [];
  return chosen(tiers, q).flatMap((t, tier) => {
    const places: Place[] = [];
    if (t) for (let item = 0; item < itemCount(t); item++) if (itemText(t, item).search(p) >= 0) places.push({ tier, item });
    return places;
  });
}

/** In an expression, $1 or \1 stands for the first part in brackets, and $& for all that was found. */
const filled = (q: Query, replacement: string): string | (() => string) =>
  q.match === "expression" ? replacement.replace(/\\(\d)/g, "$$$1") : () => replacement;

export const replaced = (text: string, q: Query, replacement: string): string => {
  const p = pattern(q);
  return p ? text.replace(p, filled(q, replacement) as string) : text;
};

export function replaceAll(tiers: AnnotationTier[], q: Query, replacement: string): { tiers: AnnotationTier[]; changed: number } {
  let changed = 0;
  const next = tiers.map((t, i) => {
    if (q.tier !== null && q.tier !== i) return t;
    const r = mapLabels([t], (text) => replaced(text, q, replacement));
    changed += r.changed;
    return r.tiers[0]!;
  });
  return { tiers: changed ? next : tiers, changed };
}

export interface Count {
  text: string;
  count: number;
  /** Seconds together; 0 for points. */
  duration: number;
}

/** The different labels that match, or all; the most frequent first. */
export function counts(tiers: AnnotationTier[], q: Query): Count[] {
  const p = pattern(q);
  const found = new Map<string, Count>();
  for (const t of chosen(tiers, q)) {
    for (const { start, end, text } of t ? tierItems(t) : []) {
      if (p ? text.search(p) < 0 : !text.trim()) continue;
      const label = text.trim();
      const c = found.get(label) ?? { text: label, count: 0, duration: 0 };
      found.set(label, { ...c, count: c.count + 1, duration: c.duration + end - start });
    }
  }
  return [...found.values()].sort((a, b) => b.count - a.count || (a.text < b.text ? -1 : 1));
}
