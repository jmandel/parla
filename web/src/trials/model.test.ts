import { describe as group, expect, test } from "bun:test";
import type { DoubtKind, Measurement, Planted, Settings } from "./engine/types";
import {
  type Decision, type Patch, PAUSE, REACTION, arrange, badPatch, compare, decide, describe, difference, futureOf, latest, meantAt, neighbour, nextOpen,
  inForce, loudness, mainKind, phasesOf, playingAt, redo, replay, runningMedian, same, series, start, typical, undo, undone, vowelPatch,
} from "./model";

const vowel = { nlpc: 13, threshold: 0.0271, preemph: 0, window: "more narrowband" as const };
const base: Settings = { voice: "female", vowels: { EH: vowel, AE: vowel }, trials: { 9: { onset: 0.2, offset: 0.4 } } };
const by = (patch: Patch): Decision => ({ patch, log: [{ time: "2026-01-01T00:00:00Z", by: "person", action: "test" }], step: "check" });
const bad = (...trials: number[]) => by({ trials: Object.fromEntries(trials.map((t) => [t, { bad: true }])) });

group("decisions", () => {
  test("a decision for several trials is one step, and undo gives back the very same settings", () => {
    let h = decide(start(base), bad(3, 5, 8));
    expect([3, 4, 5, 8].map((t) => !!h.present.settings.trials[t]?.bad)).toEqual([true, false, true, true]);
    h = undo(h);
    expect(h.present.settings).toBe(base);
    expect(undone(h)).toEqual(bad(3, 5, 8));
    expect(Object.keys(redo(h).present.settings.trials)).toEqual(["3", "5", "8", "9"]);
  });

  test("a fix and its acceptance in one gesture are undone together and logged once", () => {
    let h = decide(start(base), by({ accepted: ["EH"] }));
    h = decide(h, by({ trials: { 2: { preemph: 0.5 } } }), "trial 2");
    h = decide(h, by({ trials: { 2: { preemph: 0.5, checked: true } } }), "trial 2");
    expect(h.present.settings.trials[2]).toEqual({ preemph: 0.5, checked: true });
    expect(h.present.decisions).toHaveLength(2);
    h = undo(h);
    expect(h.present.settings.trials[2]).toBeUndefined();
    expect(h.present.accepted).toEqual({ EH: true });
  });

  test("a gesture after undo makes a step of its own", () => {
    let h = decide(start(base), by({ trials: { 1: { preemph: 0.1 } } }), "a");
    h = decide(h, by({ trials: { 2: { preemph: 0.2 } } }), "b");
    h = decide(undo(h), by({ trials: { 1: { preemph: 0.3 } } }), "a");
    expect(h.present.decisions).toHaveLength(2);
    expect(undo(h).present.settings.trials[1]).toEqual({ preemph: 0.1 });
  });

  test("saved work comes back with undo and redo", () => {
    let h = start(base);
    for (let t = 1; t < 7; t++) h = decide(h, bad(t));
    h = undo(undo(h));
    const again = replay(base, h.present.decisions, futureOf(h));
    expect(again.present).toEqual(h.present);
    expect(latest(again)).toEqual(bad(4));
    expect(undone(again)).toEqual(bad(5));
    expect(redo(redo(again)).present.settings.trials[6]).toEqual({ bad: true });
    expect(latest(start(base))).toBeUndefined();
  });

  test("another order opens the accepted trials of that vowel again and keeps their edges", () => {
    const settings: Settings = { ...base, trials: { 1: { checked: true }, 2: { onset: 0.1, offset: 0.3, checked: true }, 3: { bad: true }, 4: { checked: true } } };
    const patch = vowelPatch(settings, settings, "EH", { nlpc: 10 }, [1, 2, 3]);
    const after = decide(start(settings), by(patch)).present;
    expect(after.settings.vowels.EH!.nlpc).toBe(10);
    expect(after.settings.trials).toEqual({ 2: { onset: 0.1, offset: 0.3 }, 3: { bad: true }, 4: { checked: true } });
    expect(after.accepted).toEqual({ EH: true });
    expect(vowelPatch(settings, settings, "EH", { nlpc: 13 }, [1, 2, 3])).toEqual({ accepted: ["EH"] });
  });

  test("the recommended order is in force until somebody decides; accepting it keeps what was judged with it", () => {
    let h = start(base);
    const shown = inForce(h.present, { EH: 10, AE: 13 });
    expect([shown.vowels.EH!.nlpc, shown.vowels.AE!.nlpc]).toEqual([10, 13]);
    expect(h.present.settings.vowels.EH!.nlpc).toBe(13);
    expect(inForce(h.present, { EH: 13 })).toBe(h.present.settings);
    // A trial is judged with order 10: from then on another recommendation changes nothing.
    h = decide(h, by({ trials: { 1: { checked: true } }, vowels: { EH: shown.vowels.EH! }, pinned: ["EH"] }));
    const now = inForce(h.present, { EH: 11 });
    expect(now.vowels.EH!.nlpc).toBe(10);
    expect(vowelPatch(h.present.settings, now, "EH", {}, [1])).toEqual({ accepted: ["EH"] });
    expect(vowelPatch(h.present.settings, now, "EH", { nlpc: 11 }, [1]).trials).toEqual({ 1: {} });
    // Nothing judged yet: accepting writes the order down.
    expect(vowelPatch(base, shown, "EH", {}, [1])).toEqual({ accepted: ["EH"], vowels: { EH: { ...vowel, nlpc: 10 } } });
    expect(inForce(undo(h).present, { EH: 11 }).vowels.EH!.nlpc).toBe(11);
  });

  test("marking a trial keeps its edges; taking the mark back opens it again", () => {
    const h = decide(start(base), by(badPatch(base, [9, 1], true)));
    expect(h.present.settings.trials).toEqual({ 1: { bad: true }, 9: { onset: 0.2, offset: 0.4, bad: true } });
    expect(decide(h, by(badPatch(h.present.settings, [9, 1], false))).present.settings.trials).toEqual(base.trials);
  });

  test("the difference of two settings leads from one to the other", () => {
    const after: Settings = { voice: "male", vowels: { ...base.vowels, AE: { ...vowel, nlpc: 11 } }, trials: { 4: { preemph: 0.4 } } };
    const patch = difference(base, after);
    expect(Object.keys(patch.vowels!)).toEqual(["AE"]);
    expect(decide(start(base), by(patch)).present.settings).toEqual(after);
    expect(difference(base, { ...base })).toEqual({});
  });

  test("changes in words", () => {
    expect(describe({}, { onset: 0.5123, offset: 0.7 })).toBe("vowel onset from automatic to 0.512, vowel offset from automatic to 0.700");
    expect(describe({ preemph: 0.4 }, { preemph: 0.4, checked: true })).toBe("accepted");
    expect(describe({ bad: true }, {})).toBe("no longer marked as bad");
    expect(describe({}, {})).toBe("");
    expect(same({ onset: 1, offset: 2 }, { offset: 2, onset: 1, preemph: undefined })).toBe(true);
    expect(same({ onset: 1 }, undefined)).toBe(false);
  });
});

group("the review queue", () => {
  const queue = [7, 2, 9, 4];
  const open = (...left: number[]) => (t: number) => left.includes(t);

  test("goes to the next open trial and round to those passed over", () => {
    expect(nextOpen(queue, null, open(7, 2, 9, 4))).toBe(7);
    expect(nextOpen(queue, 7, open(9, 4))).toBe(9);
    expect(nextOpen(queue, 4, open(2, 9))).toBe(2);
    expect(nextOpen(queue, 4, open(4))).toBeNull();
    expect(nextOpen(queue, 100, open(2))).toBe(2);
    expect(nextOpen([], 1, () => true)).toBeNull();
  });
  test("arrows also visit finished trials and stop at the ends", () => {
    expect(neighbour(queue, 2, 1)).toBe(9);
    expect(neighbour(queue, 7, -1)).toBeNull();
    expect(neighbour(queue, 4, 1)).toBeNull();
    expect(neighbour(queue, null, 1)).toBe(7);
    expect(neighbour(queue, 100, -1)).toBe(4);
  });
  test("trials that were seen keep their places; the rest is by weight", () => {
    expect(arrange([7, 2], [4, 9, 7])).toEqual([7, 2, 4, 9]);
    expect(arrange([], [3, 1])).toEqual([3, 1]);
  });
});

group("what the page shows", () => {
  test("a trial is listed under its strongest doubt, notes aside", () => {
    const d = (kind: DoubtKind, confidence: number) => ({ kind, confidence, reason: "" });
    expect(mainKind([d("edges", 0.9), d("unlike", 0.8)])).toBe("edges");
    expect(mainKind([d("jump", 0.05), d("unlike", 0.8)])).toBe("unlike");
    expect(mainKind([d("jump", 0.05)])).toBe("jump");
    expect(mainKind([])).toBeUndefined();
  });
  test("one loud knock does not set the scale, and silence has no scale of its own", () => {
    const peaks = [...Array.from({ length: 20 }, (_, i) => 0.2 + i / 1000), 0.001, 1];
    expect(loudness(peaks)).toBeCloseTo(0.217, 2);
    expect(loudness([])).toBe(1);
    expect(loudness([0, 0])).toBeGreaterThan(0);
  });
  test("typical trials are neither the silent nor the loud ones", () => {
    const all = [0.001, 0.9, 0.2, 0.21, 0.19].map((peak, i) => ({ trial: i + 1, peak }));
    expect(typical(all, 3).sort()).toEqual([3, 4, 5]);
    expect(typical(all, 9)).toHaveLength(5);
  });
});

group("along the session", () => {
  test("phases are blocks of one condition; mixed conditions have none", () => {
    const trials = Array.from({ length: 60 }, (_, i) => i + 1);
    expect(phasesOf(trials, trials.map((t) => (t <= 20 ? "baseline" : t <= 45 ? "hold" : "washout")))).toEqual([
      { name: "baseline", from: 1, to: 20 }, { name: "hold", from: 21, to: 45 }, { name: "washout", from: 46, to: 60 },
    ]);
    expect(phasesOf(trials, trials.map((t) => (t % 2 ? "up" : "none")))).toBeNull();
  });
  test("the running median follows a step and ignores one outlier", () => {
    const y = [10, 10, 99, 10, 10, 20, 20, 20, 20, 20];
    expect(runningMedian(y.map((v, i) => ({ x: i, y: v })), 5).map((p) => p.y)).toEqual([10, 10, 10, 10, 20, 20, 20, 20, 20, 20]);
    expect(runningMedian([], 5)).toEqual([]);
  });
});

group("listening", () => {
  const all = series([{ trial: 10, length: 0.6 }, { trial: 11, length: 0.45 }, { trial: 12, length: 0.7 }]);
  test("trials follow one another after a short pause, which belongs to the trial before", () => {
    expect(all[1]!.from).toBeCloseTo(0.6 + PAUSE, 9);
    expect([0, 0.7, 0.75, 1.3, 5].map((t) => playingAt(all, t))).toEqual([0, 0, 1, 1, 2]);
  });
  test("a key soon after a change means the trial before", () => {
    expect(meantAt(all, all[1]!.from + REACTION - 0.01)).toBe(0);
    expect(meantAt(all, all[1]!.from + REACTION + 0.01)).toBe(1);
    expect(meantAt(all, 0.1)).toBe(0);
  });
});

test("comparison with what was planted", () => {
  const p = (trial: number, exclude: boolean): Planted => ({ trial, what: "error", f1: 600, f2: 1800, exclude });
  const m = (trial: number, isBad: boolean, f1 = 610, f2 = 1790) => ({ trial, bad: isBad, f1, f2 }) as Measurement;
  const c = compare([p(1, true), p(2, true), p(3, false), p(4, false), p(5, false), { ...p(7, false), what: "", f1: 100 }], [m(1, true), m(2, false), m(3, false), m(4, false, 610, 2400), m(5, true), m(6, true), m(7, false), null]);
  expect(c.found.map((x) => x.trial)).toEqual([1, 3]);
  expect(c.missed.map((x) => x.trial)).toEqual([2, 4, 5]);
  expect(c.wronglyMarked).toEqual([5, 6]);
});
