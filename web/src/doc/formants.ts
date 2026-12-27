// Formants that are moved in the Edit mode: the grid of an analysis with other points in some of its lines.
import type { FormantGrid, TierPoint } from "../engine/types";
import type { Range } from "../view/timeline";
import type { FormantEdit } from "./doc";
import { within } from "./points";

/** The points of a formant (0 = F1), edited or as analysed. */
export const line = (grid: FormantGrid, edit: FormantEdit | null, i: number): TierPoint[] => edit?.lines[i] ?? grid.formants[i]!.frequency;

export const editedGrid = (grid: FormantGrid, edit: FormantEdit): FormantGrid => ({
  ...grid,
  formants: grid.formants.map((f, i) => ({ ...f, frequency: line(grid, edit, i) })),
});

export const withLine = (edit: FormantEdit, i: number, points: TierPoint[]): FormantEdit => {
  const lines = edit.lines.slice();
  while (lines.length <= i) lines.push(null);
  lines[i] = points;
  return { ...edit, lines };
};

/** Median of the points in a range, without one of all; as Praat's quantile 0.5 of the frames there. */
export function medianOf(points: readonly TierPoint[], r: Range | null): number | null {
  const values = points.filter((p) => within(p, r)).map((p) => p.value).sort((a, b) => a - b);
  if (!values.length) return null;
  const middle = (values.length - 1) / 2;
  return (values[Math.floor(middle)]! + values[Math.ceil(middle)]!) / 2;
}
