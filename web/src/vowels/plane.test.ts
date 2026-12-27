import { expect, test } from "bun:test";
import { Plane, axisTicks, limitsAround, nearest } from "./plane";

const hertz = Float64Array.from({ length: 600 }, (_, i) => 10 + i * 10);
const box = { left: 50, top: 10, width: 800, height: 600 };
const limits = { f1: [200, 1000] as [number, number], f2: [600, 3000] as [number, number] };

test("F1 grows downwards and F2 to the left, and places turn back into frequencies on every scale", () => {
  for (const scale of [(f: number) => f, Math.log10, (f: number) => 7 * Math.asinh(f / 650)]) {
    const plane = new Plane(box, limits, { hertz, scaled: hertz.map(scale) });
    expect(plane.at(200, 3000)).toEqual([50, 10]);
    const [x, y] = plane.at(1000, 600);
    expect([x, y]).toEqual([850, 610]);
    const back = plane.hertz(...plane.at(430, 1570));
    expect(back.f1).toBeCloseTo(430, 0);
    expect(back.f2).toBeCloseTo(1570, 0);
    expect(plane.hertz(-100, 5000).f1).toBeCloseTo(1000, 6);
  }
});

test("limits hold every vowel", () => {
  const l = limitsAround([{ f1: 283, f2: 2811 }, { f1: 860, f2: 1010 }], limits);
  expect(l.f1[0]).toBeLessThan(283);
  expect(l.f1[1]).toBeGreaterThan(860);
  expect(l.f2[0]).toBeLessThan(1010);
  expect(l.f2[1]).toBeGreaterThan(2811);
  expect(limitsAround([{ f1: 500, f2: 1500 }], limits).f1).toEqual([200, 800]);
  expect(limitsAround([], limits)).toBe(limits);
});

test("ticks are round and apart", () => {
  expect(axisTicks([180, 1010], (v) => v, 100)).toEqual([200, 300, 400, 500, 600, 700, 800, 900, 1000]);
  expect(axisTicks([600, 3000], (v) => Math.log10(v) * 1000, 60).length).toBeGreaterThan(2);
});

test("the nearest mark, but only within reach", () => {
  const marks: [number, number][] = [[10, 10], [30, 10]];
  expect(nearest(marks, 24, 10, 12)).toBe(1);
  expect(nearest(marks, 200, 200, 12)).toBe(-1);
});
