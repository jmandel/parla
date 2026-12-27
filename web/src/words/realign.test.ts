import { describe, expect, test } from "bun:test";
import type { IntervalTier } from "../engine/types";
import { changedPiece, intervalAt, isUnsure, outsideSilences, pieces, splice, textOf, unsureLabels } from "./realign";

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

test("a label is unsure if one of its words is, until its text is changed", () => {
  const heard = ["They", "were", "of", "a", "lake."].map((text, i) => ({ text, start: i, end: i + 1, sure: i !== 3 && i !== 1 }));
  const unsure = unsureLabels(heard, lake.intervals);
  expect(unsure).toEqual([{ text: "were", time: 2.5 }, { text: "of a", time: 3.5 }]);
  expect(lake.intervals.filter((v) => isUnsure(unsure, v)).map((v) => v.text)).toEqual(["were", "of a"]);
  expect(isUnsure(unsure, { start: 2.1, end: 3, text: "were" })).toBe(true);
  expect(isUnsure(unsure, { start: 2, end: 3, text: "where" })).toBe(false);
  expect(isUnsure(undefined, lake.intervals[1]!)).toBe(false);
});

test("a pause belongs to no word, and long stretches are divided at their longest gap", () => {
  const word = (text: string, start: number, end: number) => ({ text, start, end });
  const three = pieces([word("a", 1, 1.5), word("b", 1.6, 2), word("c", 3, 3.4), word("d", 4, 4.2)], 0, 5);
  expect(three).toEqual([{ from: 0, to: 2.5, text: "a b" }, { from: 2.5, to: 3.7, text: "c" }, { from: 3.7, to: 5, text: "d" }]);
  const words = Array.from({ length: 60 }, (_, i) => word(`w${i}`, i, i + (i === 24 ? 0.75 : 0.8)));
  const p = pieces(words, 0, 60);
  expect(p.map((x) => x.text).join(" ")).toBe(words.map((w) => w.text).join(" "));
  expect([p[0]!.from, p.at(-1)!.to]).toEqual([0, 60]);
  p.slice(1).forEach((x, i) => expect(x.from).toBe(p[i]!.to));
  p.forEach((x) => expect(x.to - x.from).toBeLessThanOrEqual(12.5));
  expect(p.some((x) => x.from > 24.7 && x.from < 25)).toBe(true);
  expect(pieces([], 0, 5)).toEqual([]);
});

test("a silence in the sound separates words that were heard without one", () => {
  const heard = [{ text: "for", start: 3.9, end: 4.1 }, { text: "me.", start: 4.1, end: 4.5 }, { text: "She", start: 4.5, end: 5.1 }, { text: "is", start: 5.1, end: 5.2 }];
  const fixed = outsideSilences(heard, [{ start: 0, end: 3.4 }, { start: 4.25, end: 4.92 }, { start: 5.9, end: 7 }]);
  expect(fixed.map((w) => [w.start, w.end])).toEqual([[3.9, 4.1], [4.1, 4.25], [4.92, 5.1], [5.1, 5.2]]);
  expect(pieces(fixed, 0, 7).map((p) => p.text)).toEqual(["for me.", "She is"]);
});

test("a word that was given the silence before it begins with the sound", () => {
  // From a phone: 13 s of silence, then "Don't ask me".
  const heard = [{ text: "Don't", start: 0, end: 13.4 }, { text: "ask", start: 13.4, end: 13.7 }, { text: "me", start: 13.7, end: 13.8 }];
  const silences = [{ start: 0, end: 13.27 }, { start: 15, end: 19 }];
  expect(outsideSilences(heard, silences)[0]).toMatchObject({ start: 13.27, end: 13.4 });
  expect(pieces(outsideSilences(heard, silences), 0, 19).map((p) => p.text)).toEqual(["Don't ask me"]);
  // Wholly inside: to the nearer end, and never before the word in front of it.
  const inside = outsideSilences([{ text: "a", start: 1, end: 1.2 }, { text: "b", start: 12, end: 12.2 }, { text: "c", start: 13.3, end: 13.5 }], silences);
  expect(inside.map((w) => w.start)).toEqual([0, 13.27, 13.3]);
  expect(outsideSilences(heard, [])).toEqual(heard);
});

test("the word at a place in the text", () => {
  const text = textOf(lake); // They were of a lake.
  const at = (place: number) => lake.intervals[intervalAt(lake, text, place)]?.text;
  expect([0, 2, 4, 5, 9, 10, 13, 14, 15, 20].map(at)).toEqual(["They", "They", "They", "were", "were", "of a", "of a", "of a", "lake.", "lake."]);
});
