// What the pitch, duration and formant points of the Edit mode have in common: finding, dragging, adding, removing.
import { edit, finishGesture, report } from "../actions";
import { editedFormants, highestCeiling } from "../doc/doc";
import { line, medianOf, withLine } from "../doc/formants";
import { DURATION_LIMITS, PITCH_LIMITS, addPoint, movePoint, multiply, semitones, valueAt, within } from "../doc/points";
import { type Layout, plotOf } from "../draw/canvas";
import { type Scale, yOf } from "../draw/tracks";
import { engine } from "../engine-instance";
import type { TierPoint } from "../engine/types";
import { type PointFocus, type PointKind, store } from "../store";
import { type Range, type View, timeToX } from "../view/timeline";
import type { Drag, Point } from "./pointer";

/** A selection, not a cursor. */
export const range = (s: Range | null): Range | null => (s && s.to > s.from ? s : null);

const present = () => store.get().history!.present;
const formantCeiling = () => highestCeiling(editedFormants(present()));

export const limits = (kind: PointKind) =>
  kind === "pitch" ? PITCH_LIMITS : kind === "duration" ? DURATION_LIMITS : { min: 50, max: formantCeiling() };

export const setPoints = (kind: PointKind, points: TierPoint[], gesture: string | null = null) =>
  edit((d) => {
    if (kind === "pitch") return { ...d, pitchPoints: points };
    if (kind === "duration") return { ...d, durationPoints: points };
    return { ...d, formantEdit: withLine(d.formantEdit ?? { settings: d.settings.formant, lines: [] }, kind, points) };
  }, gesture);

export function pointsOf(kind: PointKind): TierPoint[] | null {
  const s = store.get();
  const d = present();
  if (kind === "duration") return d.durationPoints;
  if (kind === "pitch") return d.pitchPoints ?? s.points.value;
  return s.grid.value?.formants[kind] ? line(s.grid.value, d.formantEdit, kind) : null;
}

/** All formants, as kinds of points. */
export const formantKinds = (): number[] => store.get().grid.value?.formants.map((_, i) => i) ?? [];

export const setActive = (point: PointFocus | null) => store.set({ point });

/** The point under the pointer and its distance in pixels. */
export function nearestPoint(points: TierPoint[], p: { x: number; y: number }, view: View, layout: Layout, scale: Scale, height: number, reach: number): { index: number; distance: number } | null {
  let best: { index: number; distance: number } | null = null;
  points.forEach((q, index) => {
    const distance = Math.hypot(timeToX(view, plotOf(layout), q.time) - p.x, yOf(scale, height, q.value) - p.y);
    if (distance <= (best?.distance ?? reach)) best = { index, distance };
  });
  return best;
}

export function add(kind: PointKind, time: number, value: number): void {
  const next = addPoint(pointsOf(kind) ?? [], time, value, limits(kind));
  setPoints(kind, next);
  setActive({ kind, index: next.findIndex((p) => p.time === time) });
}

/** A point at the cursor that leaves the line as it is, ready to be dragged. */
export function addAtCursor(kind: PointKind): void {
  const { selection } = store.get();
  if (selection) add(kind, selection.from, valueAt(pointsOf(kind) ?? [], selection.from, kind === "pitch" ? 100 : 1));
}

/** Which points Remove takes: the one clicked last, or those in the selection. */
export function removable(kind: PointKind, points: TierPoint[] | null, active: PointFocus | null, selection: Range | null): TierPoint[] {
  if (!points) return [];
  if (active?.kind === kind && points[active.index]) return [points[active.index]!];
  // The formants are one group: a point clicked in one of them speaks for all.
  if (typeof active?.kind === "number" && typeof kind === "number") return [];
  const r = range(selection);
  return r ? points.filter((p) => within(p, r)) : [];
}

export function remove(kinds: PointKind[]): void {
  const { point, selection } = store.get();
  const gesture = `remove ${performance.now()}`;
  for (const kind of kinds) {
    const points = pointsOf(kind);
    const gone = new Set(removable(kind, points, point, selection));
    if (gone.size) setPoints(kind, points!.filter((p) => !gone.has(p)), gesture);
  }
  finishGesture();
  setActive(null);
}

/** Up and down keys: by a semitone, or by 5%. */
export function nudge(steps: number): void {
  const { point, selection } = store.get();
  const kind = point?.kind ?? "pitch";
  const list = pointsOf(kind);
  if (!list) return;
  const factor = kind === "duration" ? 1.05 ** steps : semitones(steps);
  const only = point && list[point.index];
  const { min, max } = limits(kind);
  setPoints(
    kind,
    only
      ? list.map((p) => (p === only ? { ...p, value: Math.min(Math.max(p.value * factor, min), max) } : p))
      : multiply(list, range(selection), factor, limits(kind)),
  );
}

/** Points of a formant multiplied by a factor in a range or everywhere. The engine lets the change grow and fade, so that it makes no jump. */
async function scaled(points: TierPoint[], factor: number, r: Range | null, kind: number): Promise<TierPoint[]> {
  if (!r) return multiply(points, null, factor, limits(kind));
  // Only these points go to the engine: a long recording has very many.
  const inside = points.filter((p) => within(p, r));
  const { duration } = store.get().recording!.info;
  const grid = { xmin: 0, xmax: duration, formants: [{ frequency: inside, bandwidth: [{ time: 0, value: 50 }] }] };
  const moved = (await engine.shiftFormant(grid, 0, { factor }, r.from, r.to)).formants[0]!.frequency;
  return [...points.filter((p) => p.time < r.from), ...multiply(moved, null, 1, limits(kind)), ...points.filter((p) => p.time > r.to)];
}

/** Changes of formants wait for each other, because each starts from the points that the last one left. */
let queue: Promise<unknown> = Promise.resolve();
const next = (f: () => Promise<void>) => {
  queue = queue.then(f).catch(report);
};

export const scaleFormants = (kinds: number[], factor: number, r: Range | null): void =>
  next(async () => {
    const lines = await Promise.all(kinds.map((k) => scaled(pointsOf(k)!, factor, r, k)));
    changeLines(kinds, lines);
  });

/** Several lines in one step of the history. */
export function changeLines(kinds: number[], lines: TierPoint[][]): void {
  const gesture = `formants ${performance.now()}`;
  kinds.forEach((k, i) => setPoints(k, lines[i]!, gesture));
  finishGesture();
}

/** Moves a formant so that its median in the range becomes this one; its movement is kept. */
export const setMedian = (kind: number, target: number, r: Range | null): void =>
  next(async () => {
    const points = pointsOf(kind)!;
    const now = medianOf(points, r);
    if (now === null) return;
    let factor = target / now;
    let moved = points;
    // The ends of the range move less than its middle, so the median needs a few steps.
    for (let i = 0; i < 20; i++) {
      moved = await scaled(points, factor, r, kind);
      const got = medianOf(moved, r)!;
      if (Math.abs(got - target) < 0.05) break;
      factor = Math.min(Math.max(factor * (target / got), 0.1), 10);
    }
    setPoints(kind, moved);
  });

/** Dragging a point; if it lies in the selection, all selected points of the line go up or down with it. */
export function pointDrag(start: Point, y: (p: Point) => number, kind: PointKind, index: number, scale: Scale, height: number): Drag {
  const points = pointsOf(kind)!;
  const s = store.get();
  const selected = range(s.selection);
  const point = points[index]!;
  const group = selected && within(point, selected);
  const gesture = `point ${performance.now()}`;
  const offset = yOf(scale, height, point.value) - y(start);
  const shift = start.time - point.time;
  const { duration } = s.recording!.info;
  let latest = 0;
  let last: Promise<void> = Promise.resolve();
  const moveGroup = async (factor: number) => {
    const mine = ++latest;
    const moved = typeof kind === "number" ? await scaled(points, factor, selected, kind) : multiply(points, selected, factor, limits(kind));
    if (mine === latest) setPoints(kind, moved, gesture);
  };
  return {
    move: (p) => {
      const value = Math.max(1e-3, scale.hi - ((y(p) + offset) / height) * (scale.hi - scale.lo));
      if (group) last = moveGroup(value / point.value).catch(report);
      else setPoints(kind, movePoint(points, index, p.time - shift, value, limits(kind), duration), gesture);
    },
    end: () => {
      if (typeof kind === "number" && group) next(() => last.then(finishGesture));
      else finishGesture();
    },
    cancel: () => {
      latest++;
      setPoints(kind, points, gesture);
      finishGesture();
    },
  };
}
