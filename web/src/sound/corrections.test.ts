import { expect, test } from "bun:test";
import type { Doc } from "../doc/doc";
import type { PitchEdits } from "../engine/types";
import { fitting, moveCorrections, withLost } from "./corrections";

const c = (from: number, frequency: number) => ({ from, to: from + 0.01, frequency });
const edits: PitchEdits = { corrections: [c(0.5, 100), c(1.5, 110), c(2.5, 0)], steps: [] };
const doc = { settings: { pitch: {}, voice: {} }, pitchEdits: edits, pulseEdits: { removed: [0.4, 1.4], added: [2.4] } } as unknown as Doc;
// The second between 1 and 2 is cut out.
const engine = { followTimes: async (t: Float64Array) => t.map((x) => (x >= 1 && x < 2 ? NaN : x >= 2 ? x - 1 : x)) };
const cut = [{ from: 1, to: 2, duration: 0, content: "new" as const }];

test("corrections move with the sound; those that were cut out are gone", async () => {
  const d = await moveCorrections(engine, doc, { kind: "cut", from: 1, to: 2 }, cut);
  expect(d.pitchEdits!.corrections.map((x) => [x.from, x.frequency])).toEqual([[0.5, 100], [1.5, 0]]);
  expect(d.pulseEdits!.removed).toEqual([0.4]);
  expect(d.pulseEdits!.added[0]).toBeCloseTo(1.4, 12);
});

test("a frame that the cut went through stays whole", async () => {
  const half = { ...doc, pitchEdits: { corrections: [c(0.992, 90)], steps: [] } } as Doc;
  const [x] = (await moveCorrections(engine, half, { kind: "cut", from: 1, to: 2 }, cut)).pitchEdits!.corrections;
  expect([x!.from, x!.to].map((t) => t.toFixed(3))).toEqual(["0.992", "1.002"]);
});

test("in a stretch that was reversed or silenced they mean nothing any more; elsewhere they stay as they are", async () => {
  const d = await moveCorrections(engine, doc, { kind: "reverse", from: 1, to: 2 }, []);
  expect(d.pitchEdits!.corrections).toEqual([edits.corrections[0]!, edits.corrections[2]!]);
  expect(d.pulseEdits).toEqual({ removed: [0.4], added: [2.4] });
  const level = await moveCorrections(engine, doc, { kind: "level", from: 1, to: 2, dB: 3 }, []);
  expect(level.pitchEdits).toEqual(edits);
  const none = await moveCorrections(engine, { ...doc, pitchEdits: { corrections: [c(1.2, 1)], steps: [] }, pulseEdits: null }, { kind: "silence", from: 1, to: 2 }, []);
  expect([none.pitchEdits, none.pulseEdits]).toEqual([null, null]);
});

test("what does not fit is kept beside the next change, but not at its place", () => {
  expect(withLost({ corrections: [c(1.5, 200)], steps: [] }, [c(0.5, 100), c(1.505, 110)])!.corrections).toEqual([c(0.5, 100), c(1.5, 200)]);
  expect(withLost({ corrections: [], steps: [] }, [])).toBeNull();
});

test("the fit is asked for once for the same analysis, and again after a failure", async () => {
  let calls = 0;
  const fit = fitting({ fitPitchEdits: async (_id, _s, e) => (calls++ === 0 ? Promise.reject(new Error("no")) : { edits: e, lost: [] }), fitPulseEdits: async (_id, _s, e) => ({ edits: e, lost: [] }) });
  expect(await fit.pitch(1, doc).catch((e) => e.message)).toBe("no");
  await fit.pitch(1, doc);
  await fit.pitch(1, { ...doc });
  expect(calls).toBe(2);
  await fit.pitch(2, doc);
  expect(calls).toBe(3);
  expect(await fit.pitch(2, { ...doc, pitchEdits: null })).toBeNull();
});
