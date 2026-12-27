import { describe, expect, test } from "bun:test";
import {
  MIN_SPAN, clampRange, edgeAt, followPlayhead, orderedRange, reveal, scrollBy, snap, span,
  ticks, timeToX, wholeView, windowAt, xToTime, zoomAt, zoomToRange,
} from "./timeline";

const plot = { left: 50, width: 1000 };
const view = { duration: 10, from: 2, to: 4 };

test("time and pixels are inverse", () => {
  for (const t of [2, 2.5, 3.999]) expect(xToTime(view, plot, timeToX(view, plot, t))).toBeCloseTo(t, 12);
  expect(timeToX(view, plot, 2)).toBe(50);
  expect(timeToX(view, plot, 4)).toBe(1050);
});

test("a pixel outside the recording gives its start or end", () => {
  expect(xToTime(wholeView(10), plot, -500)).toBe(0);
  expect(xToTime(wholeView(10), plot, 5000)).toBe(10);
});

describe("zoom", () => {
  test("keeps the time under the pointer in place", () => {
    const x = timeToX(view, plot, 2.3);
    const z = zoomAt(view, 1.7, 2.3);
    expect(span(z)).toBeCloseTo(2 / 1.7, 12);
    expect(timeToX(z, plot, 2.3)).toBeCloseTo(x, 9);
  });
  test("out and back in returns to the same view away from the ends", () => {
    const z = zoomAt(zoomAt(view, 0.5, 3), 2, 3);
    expect(z.from).toBeCloseTo(2, 12);
    expect(z.to).toBeCloseTo(4, 12);
  });
  test("stays inside the recording and above the smallest span", () => {
    expect(zoomAt(view, 1e-9, 3)).toEqual(wholeView(10));
    expect(span(zoomAt(view, 1e9, 3))).toBeCloseTo(MIN_SPAN, 12);
    const end = zoomAt({ duration: 10, from: 8, to: 10 }, 0.8, 8.1);
    expect(end.to).toBeLessThanOrEqual(10);
    expect(end.from).toBeGreaterThanOrEqual(0);
  });
  test("works for a recording shorter than the smallest span", () => {
    expect(zoomAt(wholeView(0.001), 4, 0.0005)).toEqual(wholeView(0.001));
  });
});

test("scrolling stops at the ends and keeps the span", () => {
  expect(scrollBy(view, -5)).toEqual({ duration: 10, from: 0, to: 2 });
  expect(scrollBy(view, 50)).toEqual({ duration: 10, from: 8, to: 10 });
});

test("zoom to a range adds a margin, clipped at the ends", () => {
  const z = zoomToRange(view, { from: 5, to: 6 });
  expect(z.from).toBeCloseTo(4.95, 12);
  expect(z.to).toBeCloseTo(6.05, 12);
  expect(zoomToRange(view, { from: 0, to: 10 })).toEqual(wholeView(10));
});

test("reveal scrolls only when needed", () => {
  expect(reveal(view, 3)).toBe(view);
  expect(reveal(view, 1)).toEqual({ duration: 10, from: 1, to: 3 });
  expect(reveal(view, 5)).toEqual({ duration: 10, from: 3, to: 5 });
});

test("the playhead turns the page", () => {
  expect(followPlayhead(view, 3.9)).toBe(view);
  expect(followPlayhead(view, 4.1).from).toBeCloseTo(4.1, 12);
  expect(followPlayhead(view, 9.5)).toEqual(windowAt(10, 8, 2));
});

test("ranges are ordered and clamped", () => {
  expect(orderedRange(3, 1)).toEqual({ from: 1, to: 3 });
  expect(clampRange({ from: -1, to: 12 }, 10)).toEqual({ from: 0, to: 10 });
});

test("snapping takes the nearest candidate within the tolerance", () => {
  expect(snap(1.02, [0, 1, 1.03, 2], 0.05)).toBe(1.03);
  expect(snap(1.5, [0, 1, 2], 0.05)).toBe(1.5);
});

test("selection edges are found near the pointer", () => {
  const r = { from: 2.5, to: 3 };
  expect(edgeAt(view, plot, r, 303, 6)).toBe("from");
  expect(edgeAt(view, plot, r, 545, 6)).toBe("to");
  expect(edgeAt(view, plot, r, 400, 6)).toBeNull();
  expect(edgeAt(view, plot, { from: 3, to: 3 }, 550, 6)).toBeNull();
});

test("ticks are round and carry the digits they need", () => {
  expect(ticks(0.13, 0.52, 0.09)).toEqual({ step: 0.1, digits: 1, values: [0.2, 0.3, 0.4, 0.5] });
  expect(ticks(0, 5000, 700).values).toEqual([0, 1000, 2000, 3000, 4000, 5000]);
  expect(ticks(1.2341, 1.2349, 0.0002)).toMatchObject({ digits: 4 });
});
