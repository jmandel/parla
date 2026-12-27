import { expect, test } from "bun:test";
import type { AnnotationTier } from "../engine/types";
import { codeOf, fromCodes, mapLabels, toCodes } from "./codes";
import { CODES } from "./codes.generated";

test("codes become symbols and back", () => {
  expect(fromCodes("f\\as\\dh\\at m\\o\"")).toBe("fɑðɐ mö");
  expect(toCodes("ʃɛ̃ː")).toBe("\\sh\\ef\\~^\\:f");
  expect(codeOf("ŋ")).toBe("\\ng");
  expect(codeOf("ʨ")).toBeNull();
  // No code, at the end, and no Unicode character that Praat has no code for.
  for (const text of ["a\\QQb", "\\", "\\s", "漢\\"]) expect(fromCodes(text)).toBe(text);
  expect(toCodes("漢a")).toBe("漢a");
});

test("every symbol that has a code survives the way there and back", () => {
  for (const [, symbol] of CODES) if (symbol > "\x80") expect(fromCodes(toCodes(symbol))).toBe(symbol);
});

test("only the labels that change are new", () => {
  const tiers: AnnotationTier[] = [
    { type: "points", name: "p", points: [{ time: 0, text: "x" }] },
    { type: "intervals", name: "i", intervals: [{ start: 0, end: 1, text: "\\sh" }, { start: 1, end: 2, text: "a" }] },
  ];
  const r = mapLabels(tiers, fromCodes);
  expect(r.changed).toBe(1);
  expect(r.tiers[0]).toBe(tiers[0]!);
  expect(r.tiers[1]).toEqual({ type: "intervals", name: "i", intervals: [{ start: 0, end: 1, text: "ʃ" }, { start: 1, end: 2, text: "a" }] });
  expect(mapLabels(r.tiers, fromCodes).tiers).toBe(r.tiers);
});
