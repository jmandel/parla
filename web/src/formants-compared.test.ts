import { expect, test } from "bun:test";
import type { FormantData } from "./engine/types";
import { shareFar } from "./formants-compared";

const data = (x1: number, dx: number, frames: [number, number][]): FormantData => ({
  axis: { xmin: 0, xmax: 1, nx: frames.length, dx, x1 },
  ceiling: null,
  perFrame: 2,
  hz: Float64Array.from(frames.flat()),
  bandwidth: new Float64Array(frames.length * 2),
  intensity: new Float64Array(frames.length),
});

test("the share of frames that are far apart, at the same times", () => {
  const coarse = data(0.1, 0.1, [[500, 1500], [500, 1500], [500, 2500]]);
  const fine = data(0.1, 0.05, [[510, 1500], [700, 1500], [500, 1510], [NaN, NaN], [500, 1500]]);
  expect(shareFar(fine, coarse, 0, 1)).toEqual([0.25, 0.25]);
  expect(shareFar(fine, coarse, 0.29, 0.31)).toEqual([0, 1]);
  expect(shareFar(fine, coarse, 0.24, 0.26)).toBeNull();
});
