import { expect, test } from "bun:test";
import type { FormantGrid } from "../engine/types";
import { editedGrid, line, medianOf, withLine } from "./formants";

const p = (time: number, value: number) => ({ time, value });
const grid: FormantGrid = { xmin: 0, xmax: 1, formants: [500, 1500].map((hz) => ({ frequency: [p(0.1, hz), p(0.2, hz + 10)], bandwidth: [p(0.1, 50)] })) };
const none = { settings: {} as never, lines: [] };

test("only the edited line differs from the analysis", () => {
  const edit = withLine(none, 1, [p(0.1, 1700)]);
  expect(edit.lines).toEqual([null, [p(0.1, 1700)]]);
  expect(line(grid, edit, 0)).toBe(grid.formants[0]!.frequency);
  expect(editedGrid(grid, edit).formants[1]).toEqual({ frequency: [p(0.1, 1700)], bandwidth: [p(0.1, 50)] });
  expect(editedGrid(grid, none)).toEqual(grid);
});

test("median of the points in a range", () => {
  const points = [p(0, 1), p(1, 5), p(2, 2), p(3, 100)];
  expect(medianOf(points, null)).toBe(3.5);
  expect(medianOf(points, { from: 0, to: 2 })).toBe(2);
  expect(medianOf(points, { from: 0.2, to: 0.5 })).toBeNull();
});
