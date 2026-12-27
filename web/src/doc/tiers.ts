// Changes to annotation tiers, as pure functions. A change that is not possible returns its input.
import type { AnnotationTier, Interval, IntervalTier, Point, TextGrid } from "../engine/types";
import type { Range } from "../view/timeline";

/** Boundaries never come closer than this, in seconds. */
export const MIN_INTERVAL = 0.0001;
/** Boundaries in different tiers count as aligned within this distance. */
const ALIGNED = 1e-6;

type Tiers = AnnotationTier[];

const replace = <T>(list: readonly T[], i: number, ...items: T[]): T[] => [...list.slice(0, i), ...items, ...list.slice(i + 1)];

export function newTier(type: AnnotationTier["type"], name: string, duration: number): AnnotationTier {
  return type === "intervals"
    ? { type, name, intervals: [{ start: 0, end: duration, text: "" }] }
    : { type, name, points: [] };
}

/** "Tier 1", or the first such name not in use. */
export function freeName(tiers: Tiers): string {
  for (let n = tiers.length + 1; ; n++) {
    const name = `Tier ${n}`;
    if (!tiers.some((t) => t.name === name)) return name;
  }
}

export const insertTier = (tiers: Tiers, at: number, tier: AnnotationTier): Tiers => [...tiers.slice(0, at), tier, ...tiers.slice(at)];
export const removeTier = (tiers: Tiers, i: number): Tiers => tiers.filter((_, k) => k !== i);
export const renameTier = (tiers: Tiers, i: number, name: string): Tiers =>
  tiers[i] && tiers[i].name !== name ? replace(tiers, i, { ...tiers[i], name }) : tiers;

export function moveTier(tiers: Tiers, from: number, to: number): Tiers {
  const tier = tiers[from];
  if (!tier || to < 0 || to >= tiers.length || from === to) return tiers;
  return insertTier(removeTier(tiers, from), to, tier);
}

/** Times that can be dragged: inner boundaries of an interval tier, or points. */
export function marks(tier: AnnotationTier): number[] {
  return tier.type === "points" ? tier.points.map((p) => p.time) : tier.intervals.slice(1).map((v) => v.start);
}

export const itemCount = (tier: AnnotationTier) => (tier.type === "points" ? tier.points.length : tier.intervals.length);

/** Intervals and points alike; a point starts and ends at its time. */
export const tierItems = (tier: AnnotationTier): Interval[] =>
  tier.type === "points" ? tier.points.map((p) => ({ start: p.time, end: p.time, text: p.text })) : tier.intervals;

export function itemRange(tier: AnnotationTier, i: number): Range | null {
  if (tier.type === "points") {
    const p = tier.points[i];
    return p ? { from: p.time, to: p.time } : null;
  }
  const v = tier.intervals[i];
  return v ? { from: v.start, to: v.end } : null;
}

export function itemText(tier: AnnotationTier, i: number): string {
  return (tier.type === "points" ? tier.points[i]?.text : tier.intervals[i]?.text) ?? "";
}

export function setText(tiers: Tiers, tier: number, item: number, text: string): Tiers {
  const t = tiers[tier];
  if (!t || item >= itemCount(t) || itemText(t, item) === text) return tiers;
  return replace(
    tiers,
    tier,
    t.type === "points"
      ? { ...t, points: replace(t.points, item, { ...t.points[item]!, text }) }
      : { ...t, intervals: replace(t.intervals, item, { ...t.intervals[item]!, text }) },
  );
}

/** The interval that contains `t`, or the point nearest to it. -1 if there is none. */
export function itemAt(tier: AnnotationTier, t: number): number {
  if (tier.type === "intervals") {
    const i = tier.intervals.findIndex((v) => t < v.end);
    return i < 0 ? tier.intervals.length - 1 : i;
  }
  let best = -1;
  tier.points.forEach((p, i) => {
    if (best < 0 || Math.abs(p.time - t) < Math.abs(tier.points[best]!.time - t)) best = i;
  });
  return best;
}

function split(intervals: Interval[], t: number): Interval[] {
  const i = intervals.findIndex((v) => t > v.start + MIN_INTERVAL && t < v.end - MIN_INTERVAL);
  if (i < 0) return intervals;
  const v = intervals[i]!;
  return replace(intervals, i, { ...v, end: t }, { start: t, end: v.end, text: "" });
}

/** A boundary or point at the cursor, or boundaries around a selection. The text stays in the left part. */
export function addMark(tiers: Tiers, tier: number, at: Range): Tiers {
  const t = tiers[tier];
  if (!t) return tiers;
  if (t.type === "points") {
    if (t.points.some((p) => Math.abs(p.time - at.from) < MIN_INTERVAL)) return tiers;
    const points = [...t.points, { time: at.from, text: "" }].sort((a, b) => a.time - b.time);
    return replace(tiers, tier, { ...t, points });
  }
  const intervals = at.from === at.to ? split(t.intervals, at.from) : split(split(t.intervals, at.from), at.to);
  return intervals === t.intervals ? tiers : replace(tiers, tier, { ...t, intervals });
}

const joined = (a: string, b: string) => (a && b ? `${a} ${b}` : a || b);

/** Removes mark `i` (see `marks`). The two intervals become one with both texts. */
export function removeMark(tiers: Tiers, tier: number, i: number): Tiers {
  const t = tiers[tier];
  if (!t || i < 0) return tiers;
  if (t.type === "points") {
    return i < t.points.length ? replace(tiers, tier, { ...t, points: t.points.filter((_, k) => k !== i) }) : tiers;
  }
  const [a, b] = [t.intervals[i], t.intervals[i + 1]];
  if (!a || !b) return tiers;
  const merged = { start: a.start, end: b.end, text: joined(a.text, b.text) };
  return replace(tiers, tier, { ...t, intervals: [...t.intervals.slice(0, i), merged, ...t.intervals.slice(i + 2)] });
}

function room(tier: AnnotationTier, i: number, duration: number): Range {
  if (tier.type === "points") {
    return {
      from: i > 0 ? tier.points[i - 1]!.time + MIN_INTERVAL : 0,
      to: i + 1 < tier.points.length ? tier.points[i + 1]!.time - MIN_INTERVAL : duration,
    };
  }
  return { from: tier.intervals[i]!.start + MIN_INTERVAL, to: tier.intervals[i + 1]!.end - MIN_INTERVAL };
}

function placeMark(tier: AnnotationTier, i: number, t: number): AnnotationTier {
  if (tier.type === "points") return { ...tier, points: replace(tier.points, i, { ...tier.points[i]!, time: t }) };
  const intervals = tier.intervals.slice();
  intervals[i] = { ...intervals[i]!, end: t };
  intervals[i + 1] = { ...intervals[i + 1]!, start: t };
  return { ...tier, intervals };
}

/** Moves a mark as far as its neighbours allow; `aligned` takes along the marks at the same time in all tiers. */
export function moveMark(tiers: Tiers, tier: number, i: number, to: number, duration: number, aligned: boolean): Tiers {
  const time = tiers[tier] && marks(tiers[tier])[i];
  if (time === undefined) return tiers;
  const moving = tiers.map((t, k) => {
    if (k === tier) return i;
    return aligned ? marks(t).findIndex((m) => Math.abs(m - time) <= ALIGNED) : -1;
  });
  let lo = 0;
  let hi = duration;
  moving.forEach((m, k) => {
    if (m < 0) return;
    const r = room(tiers[k]!, m, duration);
    lo = Math.max(lo, r.from);
    hi = Math.min(hi, r.to);
  });
  const t = Math.min(Math.max(to, lo), hi);
  if (hi < lo || t === time) return tiers;
  return tiers.map((x, k) => (moving[k]! < 0 ? x : placeMark(x, moving[k]!, t)));
}

/** Every boundary and point, for snapping. `except` leaves out one tier. */
export function allMarks(tiers: Tiers, except = -1): number[] {
  return tiers.flatMap((t, k) => (k === except ? [] : marks(t)));
}

function fitIntervals(tier: IntervalTier, duration: number): IntervalTier {
  const inside = tier.intervals.filter((v) => v.start < duration - MIN_INTERVAL);
  const last = inside.at(-1);
  if (!last) return newTier("intervals", tier.name, duration) as IntervalTier;
  if (Math.abs(last.end - duration) <= MIN_INTERVAL || last.end > duration) {
    return { ...tier, intervals: replace(inside, inside.length - 1, { ...last, end: duration }) };
  }
  return { ...tier, intervals: [...inside, { start: last.end, end: duration, text: "" }] };
}

/** The tiers of a TextGrid cut or extended to the length of the recording. */
export function fitTiers(grid: TextGrid, duration: number): { tiers: Tiers; difference: number } {
  const difference = grid.xmax - duration;
  const tiers = grid.tiers.map((t): AnnotationTier => {
    if (t.type === "intervals") return fitIntervals(t, duration);
    return { ...t, points: t.points.filter((p: Point) => p.time >= 0 && p.time <= duration) };
  });
  return { tiers, difference: Math.abs(difference) <= 0.001 ? 0 : difference };
}
