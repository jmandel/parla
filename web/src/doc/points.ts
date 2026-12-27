// Pitch and duration points for resynthesis. Points are ascending in time.
import type { TierPoint } from "../engine/types";
import type { Range } from "../view/timeline";

/** Two points never come closer than this, in seconds. */
const MIN_GAP = 0.0005;

export const PITCH_LIMITS = { min: 40, max: 1000 };
export const DURATION_LIMITS = { min: 0.25, max: 4 };

type Limits = { min: number; max: number };
type Points = readonly TierPoint[];

const clamp = (x: number, lo: number, hi: number) => Math.min(Math.max(x, lo), hi);

export function addPoint(points: Points, time: number, value: number, limits: Limits): TierPoint[] {
  const p = { time, value: clamp(value, limits.min, limits.max) };
  return [...points.filter((q) => Math.abs(q.time - time) >= MIN_GAP), p].sort((a, b) => a.time - b.time);
}

/** Moves one point; it cannot pass its neighbours. */
export function movePoint(points: Points, i: number, time: number, value: number, limits: Limits, duration: number): TierPoint[] {
  const lo = i > 0 ? points[i - 1]!.time + MIN_GAP : 0;
  const hi = i + 1 < points.length ? points[i + 1]!.time - MIN_GAP : duration;
  const next = points.slice();
  next[i] = { time: clamp(time, lo, Math.max(lo, hi)), value: clamp(value, limits.min, limits.max) };
  return next;
}

/** Without a range (or with only a cursor), all points are in it. */
export const within = (p: TierPoint, r: Range | null) => !r || r.from === r.to || (p.time >= r.from && p.time <= r.to);

/** Multiplies the values in the range, for shifts in semitones. */
export function multiply(points: Points, r: Range | null, factor: number, limits: Limits): TierPoint[] {
  return points.map((p) => (within(p, r) ? { ...p, value: clamp(p.value * factor, limits.min, limits.max) } : p));
}

/** Widens or narrows the pitch range around its geometric mean, so that distances in semitones scale. */
export function scaleRange(points: Points, r: Range | null, factor: number, limits: Limits): TierPoint[] {
  const inside = points.filter((p) => within(p, r));
  if (!inside.length) return points.slice();
  const centre = inside.reduce((s, p) => s + Math.log(p.value), 0) / inside.length;
  return points.map((p) =>
    within(p, r) ? { ...p, value: clamp(Math.exp(centre + (Math.log(p.value) - centre) * factor), limits.min, limits.max) } : p,
  );
}

/** A constant value inside the range, with steep edges so that the rest stays as it is. */
export function setRange(points: Points, r: Range | null, value: number): TierPoint[] {
  if (!r || r.from === r.to) return [{ time: 0, value }];
  const [before, after] = [valueAt(points, r.from - MIN_GAP, 1), valueAt(points, r.to + MIN_GAP, 1)];
  const edges = [
    { time: r.from - MIN_GAP, value: before },
    { time: r.from, value },
    { time: r.to, value },
    { time: r.to + MIN_GAP, value: after },
  ];
  const outside = points.filter((p) => p.time < r.from - MIN_GAP || p.time > r.to + MIN_GAP);
  return [...outside, ...edges.filter((p) => p.time >= 0)].sort((a, b) => a.time - b.time);
}

export const semitones = (n: number) => 2 ** (n / 12);

/** Linear between points and constant outside them; `otherwise` when there are none. */
export function valueAt(points: Points, t: number, otherwise: number): number {
  const i = points.findIndex((p) => p.time >= t);
  if (points.length === 0) return otherwise;
  if (i === 0) return points[0]!.value;
  if (i < 0) return points.at(-1)!.value;
  const [a, b] = [points[i - 1]!, points[i]!];
  return a.value + ((b.value - a.value) * (t - a.time)) / (b.time - a.time);
}

/** Where time `t` of the original lies in the result: the integral of the relative duration up to `t`. */
export function toResultTime(duration: Points, t: number): number {
  let sum = 0;
  let at = 0;
  let value = valueAt(duration, 0, 1);
  for (const p of duration) {
    if (p.time >= t) break;
    sum += ((p.time - at) * (value + p.value)) / 2;
    at = p.time;
    value = p.value;
  }
  return sum + ((t - at) * (value + valueAt(duration, t, 1))) / 2;
}

/** The inverse of `toResultTime`, for drawing the playhead of the result over the original. */
export function toOriginalTime(duration: Points, result: number, length: number): number {
  let lo = 0;
  let hi = length;
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (toResultTime(duration, mid) < result) lo = mid;
    else hi = mid;
  }
  return (lo + hi) / 2;
}
