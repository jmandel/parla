import { expect, test } from "bun:test";
import { nearestCrossing } from "./zero";

test("the nearest zero crossing, and whether it is certain", () => {
  const s = { samples: [1, 1, -1, -1, -1, -1, 3, 1], first: 10, rate: 10 };
  // Between samples 11 and 12, at 1.15 and 1.25 s.
  expect(nearestCrossing(s, 1.3)).toEqual({ time: 1.2, sure: true });
  expect(nearestCrossing(s, 1.22).time).toBeCloseTo(1.2, 12);
  // A quarter of the way from -1 to 3.
  expect(nearestCrossing(s, 1.5).time).toBeCloseTo(1.575, 12);
  // Something nearer could lie before the first sample.
  expect(nearestCrossing(s, 1.06)).toEqual({ time: 1.2, sure: false });
  expect(nearestCrossing({ ...s, samples: [1, 2] }, 1.1)).toEqual({ time: null, sure: false });
  // Zero counts as positive.
  expect(nearestCrossing({ samples: [0, 1, 0, -1], first: 0, rate: 1 }, 1).time).toBe(2.5);
});
