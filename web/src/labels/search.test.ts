import { expect, test } from "bun:test";
import type { AnnotationTier } from "../engine/types";
import { type Query, QueryError, counts, find, replaceAll } from "./search";

const intervals = (name: string, ...texts: string[]): AnnotationTier => ({ type: "intervals", name, intervals: texts.map((text, i) => ({ start: i, end: i + 1, text })) });
const tiers: AnnotationTier[] = [
  intervals("phones", "a", "aa", "", " a ", "b.c"),
  { type: "points", name: "tones", points: [{ time: 1, text: "H*" }, { time: 2, text: "a" }] },
];
const q = (text: string, match: Query["match"] = "contains", tier: number | null = null): Query => ({ text, match, tier });
const at = (query: Query) => find(tiers, query).map((p) => `${p.tier}.${p.item}`);

test("finding: a part, a whole label, an expression, in one tier or all", () => {
  expect(at(q("a"))).toEqual(["0.0", "0.1", "0.3", "1.1"]);
  expect(at(q("a", "whole"))).toEqual(["0.0", "0.3", "1.1"]);
  expect(at(q("", "whole", 0))).toEqual(["0.2"]);
  expect(at(q(""))).toEqual([]);
  // Plain text has no special characters.
  expect(at(q("."))).toEqual(["0.4"]);
  expect(at(q("*"))).toEqual(["1.0"]);
  expect(at(q("^a+$", "expression", 0))).toEqual(["0.0", "0.1"]);
  expect(() => find(tiers, q("(", "expression"))).toThrow(QueryError);
});

test("replacing", () => {
  const texts = (query: Query, by: string) => {
    const r = replaceAll(tiers, query, by);
    return [r.changed, ...r.tiers.map((t) => (t.type === "points" ? t.points : t.intervals).map((x) => x.text).join("|"))];
  };
  expect(texts(q("a"), "o")).toEqual([4, "o|oo|| o |b.c", "H*|o"]);
  // $ and \ are plain here.
  expect(texts(q("a", "whole", 0), "$&\\1")).toEqual([2, "$&\\1|aa||$&\\1|b.c", "H*|a"]);
  expect(texts(q("(.)\\.(.)", "expression"), "\\2$1$&")).toEqual([1, "a|aa|| a |cbb.c", "H*|a"]);
  expect(replaceAll(tiers, q("x"), "y").tiers).toBe(tiers);
  expect(replaceAll(tiers, q("b", "contains", 1), "y").tiers).toBe(tiers);
});

test("counting", () => {
  expect(counts(tiers, q("", "contains", 0))).toEqual([
    { text: "a", count: 2, duration: 2 }, { text: "aa", count: 1, duration: 1 }, { text: "b.c", count: 1, duration: 1 },
  ]);
  expect(counts(tiers, q("a", "whole"))).toEqual([{ text: "a", count: 3, duration: 2 }]);
});
