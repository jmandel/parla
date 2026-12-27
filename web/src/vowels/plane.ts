// The vowel plane: F1 grows downwards and F2 to the left, on the chosen scale. Pure geometry.

/** Positions of round frequencies on a scale, from the engine, to convert between the two without waiting. */
export interface Ruler {
  hertz: Float64Array;
  scaled: Float64Array;
}

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** What the plane shows, in Hz. */
export interface Limits {
  f1: [number, number];
  f2: [number, number];
}

/** Linear interpolation in ascending values. */
function interpolate(from: Float64Array, to: Float64Array, x: number): number {
  let [lo, hi] = [0, from.length - 1];
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (from[mid]! <= x) lo = mid;
    else hi = mid;
  }
  const [a, b] = [from[lo]!, from[hi]!];
  return to[lo]! + ((to[hi]! - to[lo]!) * (x - a)) / (b - a);
}

export class Plane {
  private readonly ends: { f1: [number, number]; f2: [number, number] };
  constructor(
    readonly box: Box,
    readonly limits: Limits,
    private readonly ruler: Ruler,
  ) {
    const on = ([a, b]: [number, number]): [number, number] => [this.scale(a), this.scale(b)];
    this.ends = { f1: on(limits.f1), f2: on(limits.f2) };
  }

  scale = (hz: number): number => interpolate(this.ruler.hertz, this.ruler.scaled, hz);

  /** From values on the scale: means and outlines come from the engine like this. */
  x = (f2: number): number => this.box.left + ((this.ends.f2[1] - f2) / (this.ends.f2[1] - this.ends.f2[0])) * this.box.width;
  y = (f1: number): number => this.box.top + ((f1 - this.ends.f1[0]) / (this.ends.f1[1] - this.ends.f1[0])) * this.box.height;

  /** From Hz. */
  at = (f1: number, f2: number): [x: number, y: number] => [this.x(this.scale(f2)), this.y(this.scale(f1))];

  /** The frequencies at a place, inside the limits. */
  hertz(x: number, y: number): { f1: number; f2: number } {
    const part = (v: number) => Math.min(Math.max(v, 0), 1);
    const [across, down] = [part((x - this.box.left) / this.box.width), part((y - this.box.top) / this.box.height)];
    const back = (v: number) => interpolate(this.ruler.scaled, this.ruler.hertz, v);
    return {
      f1: back(this.ends.f1[0] + down * (this.ends.f1[1] - this.ends.f1[0])),
      f2: back(this.ends.f2[1] - across * (this.ends.f2[1] - this.ends.f2[0])),
    };
  }
}

/** Limits that hold all these places with some room, and are not smaller than a small voice needs. */
export function limitsAround(places: { f1: number; f2: number }[], otherwise: Limits): Limits {
  if (!places.length) return otherwise;
  const around = (values: number[], least: number, step: number): [number, number] => {
    const [lo, hi] = [Math.min(...values), Math.max(...values)];
    const room = Math.max((hi - lo) * 0.08, (least - (hi - lo)) / 2);
    return [Math.max(step, Math.floor((lo - room) / step) * step), Math.ceil((hi + room) / step) * step];
  };
  return { f1: around(places.map((p) => p.f1), 600, 50), f2: around(places.map((p) => p.f2), 1600, 100) };
}

/** Round frequencies whose places are at least `apart` pixels from each other. */
export function axisTicks([lo, hi]: [number, number], place: (hz: number) => number, apart: number): number[] {
  for (const step of [50, 100, 200, 250, 500, 1000]) {
    const all: number[] = [];
    for (let v = Math.ceil(lo / step) * step; v <= hi; v += step) all.push(v);
    // On other scales than hertz the high frequencies crowd first.
    if (all.every((v, i) => i === 0 || Math.abs(place(v) - place(all[i - 1]!)) >= apart)) return all;
  }
  return [lo, hi];
}

/** The nearest of these places within `reach` pixels, or -1. */
export function nearest(places: [number, number][], x: number, y: number, reach: number): number {
  let best = -1;
  let distance = reach;
  places.forEach(([a, b], i) => {
    // Labels are wider than high.
    const d = Math.hypot((a - x) / 1.4, b - y);
    if (d <= distance) [best, distance] = [i, d];
  });
  return best;
}
