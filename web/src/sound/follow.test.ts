import { expect, test } from "bun:test";
import type { Doc } from "../doc/doc";
import type { TimeChange } from "../engine/types";
import { type Follower, follow, lossNotice, placeOf } from "./follow";
import { inWords } from "./words";

const doc = { tiers: [{ type: "points", name: "p", points: [{ time: 3, text: "x" }] }] } as unknown as Doc;
const cut: TimeChange[] = [{ from: 1, to: 2, duration: 0, content: "new" }];
const calls: unknown[] = [];
const engine: Follower = {
  followEdit: async (grid, changes, inserted) => {
    calls.push([grid.xmax, changes, inserted]);
    return { grid: { ...grid, tiers: [{ type: "points", name: "p", points: [{ time: 2, text: "x" }] }] }, lost: [{ tier: "p", text: "y", start: 1.5, end: 1.5 }] };
  },
  followTimes: async (times) => times.map((t) => (t >= 1 && t < 2 ? NaN : t >= 2 ? t - 1 : t)),
};

test("a cut: tiers and lost labels from the engine, the cursor where it was made", async () => {
  const r = await follow(engine, doc, { kind: "cut", from: 1, to: 2 }, cut, { from: 1, to: 2 }, 4, 3);
  expect(calls).toEqual([[4, cut, null]]);
  expect(r.selection).toEqual({ from: 1, to: 1 });
  expect(r.doc.tiers[0]).toMatchObject({ points: [{ time: 2 }] });
  expect(lossNotice(r.lost, ["p"])).toBe("1 label removed: “y”.");
});

test("a paste is selected, a kept part keeps the selection inside it, and without a change of time nothing moves", async () => {
  expect(placeOf({ kind: "paste", from: 1, to: 1, source: "a" }, [{ from: 1, to: 1, duration: 0.5, content: "new" }])).toEqual({ from: 1, to: 1.5 });
  const keep = await follow(engine, doc, { kind: "keep", from: 2, to: 4 }, cut, { from: 2, to: 4 }, 4, 3);
  expect(keep.selection).toEqual({ from: 1, to: 3 });
  const selection = { from: 1, to: 2 };
  const same = await follow(engine, doc, { kind: "reverse", from: 1, to: 2 }, [], selection, 4, 4);
  expect(same.doc).toBe(doc);
  expect(same.selection).toBe(selection);
});

test("only labels with text are losses, and not too many are named", () => {
  const l = (text: string) => ({ tier: "t", text, start: 0, end: 1 });
  expect(lossNotice([l(""), l(" ")], ["t"])).toBeNull();
  expect(lossNotice([..."abcdefg"].map(l), ["t"])).toBe("7 labels removed: “a”, “b”, “c”, “d”, “e” and 2 more.");
  expect(lossNotice([l("a"), { ...l("b"), tier: "words" }], ["t"])).toBe("1 label removed: “a”. Labels of “words” were not pasted: there is no such tier here.");
});

test("steps in words", () => {
  expect(inWords({ kind: "cut", from: 1.22449, to: 1.387 })).toBe("Cut 1.224–1.387 s");
  expect(inWords({ kind: "level", from: 0, to: 1, dB: 6 })).toBe("Level +6 dB, 0–1 s");
  expect(inWords({ kind: "paste", from: 1, to: 1, source: "a" }, () => "b.wav")).toBe("Paste “b.wav” at 1 s");
  expect(inWords({ kind: "filter", from: 0, to: 2, scale: "none", filter: { kind: "passBand", from: 500, to: 0, smoothing: 100 } })).toBe("Pass from 500 Hz, 0–2 s");
});
