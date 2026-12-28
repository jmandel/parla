import { describe, expect, test } from "bun:test";
import type { AnnotationTier, AutomaticCeiling, IntervalTier } from "../engine/types";
import { type Doc, complete, isStandard, withAutomaticCeiling, withCeilingChoice, withSpeaker, withoutCeilingChoices } from "./doc";
import { change, endGesture, redo, startHistory, undo } from "./history";
import {
  addMark, allMarks, canMerge, clearTexts, duplicateTier, fitTiers, mergeTiers, moveMarks, moveTimes, freeName, itemAt, marks, moveMark, moveTier, newTier, removeMark, setText,
} from "./tiers";
import {
  DURATION_LIMITS, PITCH_LIMITS, addPoint, movePoint, multiply, scaleRange, semitones, setRange,
  toOriginalTime, toResultTime, valueAt,
} from "./points";

describe("saved work", () => {
  const cpps = { floor: 60, fit: "robustSlow", interpolation: "parabolic" };
  const formant = { ceiling: 5500, audapter: null };
  const fresh = { settings: { cpps, formant }, tiers: [], dynamicRange: 70 } as unknown as Doc;
  const restored = (saved: object) => complete({ settings: { cpps: saved }, tiers: [] } as unknown as Doc, fresh);
  test("the former check box for a robust fit becomes a fit method", () => {
    const old = (robustFit: boolean) => restored({ floor: 75, robustFit }).settings.cpps as object;
    expect(old(true)).toEqual({ ...cpps, floor: 75 });
    expect(old(false)).toEqual({ ...cpps, floor: 75, fit: "leastSquares" });
    // Not shown as changed.
    expect(isStandard(restored({ floor: 60, robustFit: true }).settings.cpps, cpps)).toBe(true);
  });
  test("a saved method stays, and what was not saved is standard", () => {
    expect(restored({ fit: "robustSiegel" }).settings.cpps as object).toEqual({ ...cpps, fit: "robustSiegel" });
    expect(restored({}).dynamicRange).toBe(70);
  });
  test("the experiment with Audapter's method does not come back", () => {
    const saved = { settings: { formant: { ceiling: 5000, audapter: { order: null, liftering: true, past: "average" } } }, tiers: [] } as unknown as Doc;
    expect(complete(saved, fresh).settings.formant as object).toEqual({ ceiling: 5000, audapter: null });
  });
});

describe("formant ceilings", () => {
  const standard = { step: 0.05, steps: 4, finder: { qWeight: 1 }, choices: [] } as unknown as AutomaticCeiling;
  const doc = { settings: { formant: { ceiling: 5500, timeStep: null, windowLength: 0.025, automaticCeiling: null } }, lpc: { maxFrequency: 5500 } } as unknown as Doc;
  const formant = (d: Doc) => d.settings.formant;
  const at = (from: number, to: number, candidate: number) => ({ from, to, candidate });

  test("a choice for one stretch leaves the rest fixed; without choices all is as before", () => {
    const one = withCeilingChoice(doc, at(1, 2, 0), standard);
    expect(formant(one)).toMatchObject({ ceiling: 5500, timeStep: null, automaticCeiling: { finder: null, choices: [at(1, 2, 0)] } });
    expect(withoutCeilingChoices(one)).toEqual(doc);
  });
  test("a later choice replaces those inside its stretch", () => {
    const d = [at(1, 2, 0), at(3, 4, 1), at(0.5, 3.5, 2)].reduce((d, c) => withCeilingChoice(d, c, standard), doc);
    expect(formant(d).automaticCeiling!.choices).toEqual([at(3, 4, 1), at(0.5, 3.5, 2)]);
  });
  test("choices stay when the rest becomes automatic, and go with another speaker", () => {
    const d = withAutomaticCeiling(withCeilingChoice(doc, at(1, 2, 0), standard), standard);
    expect(formant(d).automaticCeiling).toMatchObject({ finder: { qWeight: 1 }, choices: [at(1, 2, 0)] });
    const male = withSpeaker(d, "male");
    expect(formant(male)).toMatchObject({ ceiling: 5000, automaticCeiling: null });
    expect(male.lpc.maxFrequency).toBe(5000);
  });
});

describe("history", () => {
  test("undo and redo step through changes; a new change drops the redo steps", () => {
    let h = change(change(startHistory(1), 2), 3);
    h = undo(h);
    expect(h.present).toBe(2);
    expect(redo(h).present).toBe(3);
    h = change(h, 9);
    expect(redo(h).present).toBe(9);
    expect(undo(undo(undo(h))).present).toBe(1);
  });
  test("one gesture is one step", () => {
    let h = startHistory(0);
    for (const x of [1, 2, 3]) h = change(h, x, "drag");
    expect(undo(h).present).toBe(0);
    h = change(endGesture(h), 4, "drag");
    expect(undo(h).present).toBe(3);
  });
  test("a change to the same value is not a step", () => {
    const h = startHistory(5);
    expect(change(h, 5)).toBe(h);
  });
});

const words = (): IntervalTier => ({
  type: "intervals",
  name: "word",
  intervals: [
    { start: 0, end: 1, text: "a" },
    { start: 1, end: 2, text: "b" },
    { start: 2, end: 3, text: "c" },
  ],
});
const covers = (tier: AnnotationTier, duration: number) => {
  if (tier.type !== "intervals") throw new Error("not an interval tier");
  expect(tier.intervals[0]!.start).toBe(0);
  expect(tier.intervals.at(-1)!.end).toBe(duration);
  tier.intervals.slice(1).forEach((v, i) => expect(v.start).toBe(tier.intervals[i]!.end));
};

describe("tiers", () => {
  test("a boundary at the cursor splits an interval and leaves the text on the left", () => {
    const [t] = addMark([words()], 0, { from: 1.5, to: 1.5 }) as [IntervalTier];
    expect(t.intervals.map((v) => v.text)).toEqual(["a", "b", "", "c"]);
    covers(t, 3);
  });
  test("a selection gets a boundary on each side", () => {
    const [t] = addMark([newTier("intervals", "x", 3)], 0, { from: 1, to: 2 }) as [IntervalTier];
    expect(marks(t)).toEqual([1, 2]);
    covers(t, 3);
  });
  test("a second boundary at the same time is refused", () => {
    const tiers = [words()];
    expect(addMark(tiers, 0, { from: 1, to: 1 })).toBe(tiers);
    expect(addMark(tiers, 0, { from: 0, to: 0 })).toBe(tiers);
  });
  test("a removed boundary joins the texts", () => {
    const [t] = removeMark([words()], 0, 0) as [IntervalTier];
    expect(t.intervals.map((v) => v.text)).toEqual(["a b", "c"]);
    covers(t, 3);
  });
  test("a boundary stops at its neighbours", () => {
    const [t] = moveMark([words()], 0, 0, 2.5, 3, false) as [IntervalTier];
    expect(marks(t)[0]).toBeLessThan(2);
    covers(t, 3);
  });
  test("aligned boundaries move together, within the room that all of them have", () => {
    const phones: AnnotationTier = {
      type: "intervals", name: "phone",
      intervals: [{ start: 0, end: 1, text: "" }, { start: 1, end: 1.2, text: "" }, { start: 1.2, end: 3, text: "" }],
    };
    const points: AnnotationTier = { type: "points", name: "tone", points: [{ time: 1, text: "H" }] };
    const free = moveMark([words(), phones, points], 0, 0, 1.1, 3, true);
    expect(free.map((t) => marks(t)[0])).toEqual([1.1, 1.1, 1.1]);
    const blocked = moveMark([words(), phones, points], 0, 0, 1.9, 3, true);
    expect(marks(blocked[0]!)[0]).toBeCloseTo(1.2, 3);
    blocked.slice(0, 2).forEach((t) => covers(t, 3));
    const alone = moveMark([words(), phones], 0, 0, 1.1, 3, false);
    expect(marks(alone[1]!)[0]).toBe(1);
  });
  test("items are found by time", () => {
    expect(itemAt(words(), 1.5)).toBe(1);
    expect(itemAt(words(), 3)).toBe(2);
    expect(itemAt({ type: "points", name: "", points: [] }, 1)).toBe(-1);
  });
  test("points stay sorted", () => {
    const tiers = addMark(addMark([newTier("points", "x", 3)], 0, { from: 2, to: 2 }), 0, { from: 1, to: 1 });
    expect(marks(tiers[0]!)).toEqual([1, 2]);
  });
  test("order, names and texts", () => {
    const tiers = [words(), { ...words(), name: "Tier 3" }];
    expect(moveTier(tiers, 0, 1).map((t) => t.name)).toEqual(["Tier 3", "word"]);
    expect(moveTier(tiers, 0, 2)).toBe(tiers);
    expect(freeName(tiers)).toBe("Tier 4");
    expect(setText(tiers, 0, 1, "b")).toBe(tiers);
    expect(allMarks(tiers, 0)).toEqual([1, 2]);
  });
  test("an imported TextGrid is fitted to the recording", () => {
    for (const duration of [2.5, 3, 4]) {
      const { tiers, difference } = fitTiers({ xmin: 0, xmax: 3, tiers: [words()] }, duration);
      covers(tiers[0]!, duration);
      expect(difference).toBeCloseTo(3 - duration, 12);
    }
  });
});

describe("points", () => {
  const p = [{ time: 1, value: 100 }, { time: 2, value: 200 }, { time: 3, value: 100 }];
  test("add and move", () => {
    expect(addPoint(p, 1.5, 5000, PITCH_LIMITS)[1]).toEqual({ time: 1.5, value: PITCH_LIMITS.max });
    expect(movePoint(p, 1, 9, 150, PITCH_LIMITS, 4)[1]!.time).toBeLessThan(3);
  });
  test("shift in semitones, only inside the range", () => {
    expect(multiply(p, { from: 1.5, to: 3 }, semitones(12), PITCH_LIMITS).map((q) => q.value)).toEqual([100, 400, 200]);
    expect(multiply(p, null, semitones(-12), PITCH_LIMITS).map((q) => q.value)).toEqual([50, 100, 50]);
  });
  test("scaling the range changes distances in semitones", () => {
    const s = scaleRange(p, null, 2, PITCH_LIMITS);
    expect(s[1]!.value / s[0]!.value).toBeCloseTo(4, 9);
    scaleRange(p, null, 0, PITCH_LIMITS).forEach((q) => expect(q.value).toBeCloseTo(2 ** (1 / 3) * 100, 9));
  });
  test("a relative duration for a selection leaves the rest alone", () => {
    const d = setRange([], { from: 1, to: 2 }, 2);
    expect([0.5, 1.5, 2.5].map((t) => valueAt(d, t, 1))).toEqual([1, 2, 1]);
    expect(toResultTime(d, 3)).toBeCloseTo(4, 2);
    const again = setRange(d, { from: 1, to: 2 }, 0.5);
    expect([0.5, 1.5, 2.5].map((t) => valueAt(again, t, 1))).toEqual([1, 0.5, 1]);
    expect(setRange(d, null, 2)).toEqual([{ time: 0, value: 2 }]);
  });
  test("values between and outside points", () => {
    expect([0, 1.5, 9].map((t) => valueAt(p, t, 1))).toEqual([100, 150, 100]);
    expect(valueAt([], 3, 1)).toBe(1);
  });
  test("time in the result is the integral of the relative duration", () => {
    expect(toResultTime([], 2)).toBe(2);
    expect(toResultTime([{ time: 1, value: 2 }], 3)).toBe(6);
    const d = [{ time: 1, value: 1 }, { time: 2, value: 2 }];
    expect(toResultTime(d, 3)).toBeCloseTo(1 + 1.5 + 2, 12);
    expect(toOriginalTime(d, 4.5, 3)).toBeCloseTo(3, 6);
    expect(DURATION_LIMITS.min).toBeGreaterThan(0);
  });
});

describe("whole tiers", () => {
  const words: AnnotationTier = { type: "intervals", name: "words", intervals: [{ start: 0, end: 1, text: "" }, { start: 1, end: 3, text: "lake" }, { start: 3, end: 4, text: "" }] };
  const phones: AnnotationTier = { type: "intervals", name: "phones", intervals: [{ start: 0, end: 1.0000001, text: "" }, { start: 1.0000001, end: 2, text: "l" }, { start: 2, end: 4, text: "k" }] };
  const tones: AnnotationTier = { type: "points", name: "tones", points: [{ time: 1, text: "H" }, { time: 2, text: "L" }] };
  const more: AnnotationTier = { type: "points", name: "more", points: [{ time: 2, text: "%" }, { time: 1.5, text: "x" }] };

  test("duplicate, under a new name", () => {
    const twice = duplicateTier(duplicateTier([words, tones], 0), 0);
    expect(twice.map((t) => t.name)).toEqual(["words", "words copy 2", "words copy", "tones"]);
    expect(twice[1]).toEqual({ ...words, name: "words copy 2" });
  });
  test("merge: all boundaries, once where both have one, and both labels", () => {
    const [merged, ...rest] = mergeTiers([words, tones, phones], 2, 0);
    expect(rest).toEqual([tones]);
    expect(merged!.name).toBe("words + phones");
    expect((merged as IntervalTier).intervals).toEqual([
      { start: 0, end: 1, text: "" }, { start: 1, end: 2, text: "lake l" }, { start: 2, end: 3, text: "lake k" }, { start: 3, end: 4, text: "k" },
    ]);
    expect(mergeTiers([tones, more], 0, 1)).toEqual([{ type: "points", name: "tones + more", points: [{ time: 1, text: "H" }, { time: 1.5, text: "x" }, { time: 2, text: "L %" }] }]);
    expect(tones.points[1]!.text).toBe("L");
    expect(canMerge([words, tones], 0, 1)).toBe(false);
    expect(mergeTiers([words, tones], 0, 1)).toEqual([words, tones]);
  });
  test("remove all text", () => {
    const [w] = clearTexts([words, tones], 0);
    expect((w as IntervalTier).intervals.map((v) => v.text)).toEqual(["", "", ""]);
    const empty = clearTexts([w!], 0);
    expect(clearTexts(empty, 0)).toBe(empty);
  });
  test("boundaries at certain times, in all tiers, both the same way", () => {
    const [w, p, t] = moveTimes([words, phones, tones], [[1, 1.02], [3, 2.99], [2, 2]], 4);
    expect([marks(w!), marks(p!), marks(t!)]).toEqual([[1.02, 2.99], [1.02, 2], [1.02, 2]]);
    // A short interval that moves as a whole keeps its length.
    const short: AnnotationTier = { type: "intervals", name: "s", intervals: [{ start: 0, end: 1, text: "" }, { start: 1, end: 1.01, text: "x" }, { start: 1.01, end: 4, text: "" }] };
    expect(marks(moveTimes([short], [[1, 1.05], [1.01, 1.06]], 4)[0]!)).toEqual([1.05, 1.06]);
    expect(marks(moveTimes([short], [[1, 0.95], [1.01, 0.96]], 4)[0]!)).toEqual([0.95, 0.96]);
  });
  test("many boundaries at once", () => {
    const [w] = moveMarks([words], 0, new Map([[0, 0.9], [1, 9]]), 4);
    expect(marks(w!)).toEqual([0.9, 4 - 0.0001]);
  });
});
