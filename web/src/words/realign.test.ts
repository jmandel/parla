import { describe, expect, test } from "bun:test";
import type { IntervalTier } from "../engine/types";
import { changedPiece, pieces, splice, textOf } from "./realign";

const tier = (...items: [number, number, string][]): IntervalTier => ({ type: "intervals", name: "words", intervals: items.map(([start, end, text]) => ({ start, end, text })) });
const lake = tier([0, 1, ""], [1, 2, "They"], [2, 3, "were"], [3, 4, "of a"], [4, 5, ""], [5, 6, "lake."], [6, 7, ""]);

describe("what is aligned again", () => {
  test("the text of a tier", () => expect(textOf(lake)).toBe("They were of a lake."));
  test("nothing", () => {
    expect(changedPiece(lake, "They were of a lake.")).toBeNull();
    expect(changedPiece(lake, "  They  were of a lake. ")).toBeNull();
  });
  test("another word: only its own stretch", () => {
    expect(changedPiece(lake, "They where of a lake.")).toEqual({ from: 2, to: 3, text: "where" });
    expect(changedPiece(lake, "They were of a leak.")).toEqual({ from: 5, to: 6, text: "leak." });
  });
  test("one word of a label with two", () => expect(changedPiece(lake, "They were of the lake.")).toEqual({ from: 3, to: 4, text: "of the" }));
  test("a new word: with its neighbours", () => expect(changedPiece(lake, "They were not of a lake.")).toEqual({ from: 2, to: 4, text: "were not of a" }));
  test("a new word at the start or the end can lie where there was silence", () => {
    expect(changedPiece(lake, "Now They were of a lake.")).toEqual({ from: 0, to: 2, text: "Now They" });
    expect(changedPiece(lake, "They were of a lake. Yes")).toEqual({ from: 5, to: 7, text: "lake. Yes" });
  });
  test("a word less: its neighbours share its time", () => {
    expect(changedPiece(lake, "They of a lake.")).toEqual({ from: 1, to: 4, text: "They of a" });
    expect(changedPiece(lake, "were of a lake.")).toEqual({ from: 0, to: 3, text: "were" });
  });
  test("a repeated word is not counted twice", () => {
    const t = tier([0, 1, "no"], [1, 2, "no"]);
    expect(changedPiece(t, "no no no")).toEqual({ from: 1, to: 2, text: "no no" });
    expect(changedPiece(t, "no")).toEqual({ from: 0, to: 2, text: "no" });
  });
  test("the first text, and no text", () => {
    expect(changedPiece(tier([0, 3, ""]), "a b")).toEqual({ from: 0, to: 3, text: "a b" });
    expect(changedPiece(lake, "")).toEqual({ from: 0, to: 7, text: "" });
  });
});

describe("putting it in", () => {
  const whole = (t: IntervalTier) => {
    expect(t.intervals[0]!.start).toBe(0);
    expect(t.intervals.at(-1)!.end).toBe(7);
    t.intervals.slice(1).forEach((v, i) => expect(v.start).toBe(t.intervals[i]!.end));
    t.intervals.forEach((v) => expect(v.end).toBeGreaterThan(v.start));
  };
  test("in the middle; silences join", () => {
    const t = splice(lake, 3, 4, [{ start: 3, end: 3.5, text: "x" }, { start: 3.5, end: 4, text: "" }]);
    whole(t);
    expect(t.intervals.map((v) => v.text)).toEqual(["", "They", "were", "x", "", "lake.", ""]);
    expect(t.intervals[4]).toEqual({ start: 3.5, end: 5, text: "" });
  });
  test("through intervals, as in a tier of phones", () => {
    const t = splice(lake, 2.5, 5.5, [{ start: 2.5, end: 5.5, text: "x" }]);
    whole(t);
    expect(t.intervals.map((v) => [v.start, v.text])).toEqual([[0, ""], [1, "They"], [2, "were"], [2.5, "x"], [5.5, "lake."], [6, ""]]);
  });
  test("everything", () => expect(splice(lake, 0, 7, [{ start: 0, end: 7, text: "" }]).intervals).toEqual([{ start: 0, end: 7, text: "" }]));
  test("does not change its input", () => {
    const before = JSON.stringify(lake);
    splice(lake, 4, 5, [{ start: 4, end: 5, text: "" }]);
    expect(JSON.stringify(lake)).toBe(before);
  });
});

test("long recordings are divided at the longest pauses", () => {
  const words = Array.from({ length: 60 }, (_, i) => ({ text: `w${i}`, start: i + (i >= 25 ? 0.5 : 0), end: i + 0.8 + (i >= 25 ? 0.5 : 0) }));
  const p = pieces(words, 0, 61);
  expect(p.map((x) => x.text).join(" ")).toBe(words.map((w) => w.text).join(" "));
  expect([p[0]!.from, p.at(-1)!.to]).toEqual([0, 61]);
  p.slice(1).forEach((x, i) => expect(x.from).toBe(p[i]!.to));
  expect(p.some((x) => x.from > 24.8 && x.from < 25.5)).toBe(true);
  expect(pieces([], 0, 5)).toEqual([]);
});
