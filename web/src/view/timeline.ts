// The one place that maps time to pixels. Every track, the overview and the axis use it.

/** The visible part of a recording that lasts `duration` seconds. */
export interface View {
  duration: number;
  from: number;
  to: number;
}

/** A selection; `from === to` is a cursor. */
export interface Range {
  from: number;
  to: number;
}

/** The horizontal part of a track that shows time, in CSS pixels. */
export interface Plot {
  left: number;
  width: number;
}

export const MIN_SPAN = 0.002;

const clamp = (x: number, lo: number, hi: number) => Math.min(Math.max(x, lo), hi);

export const span = (v: View) => v.to - v.from;

export const wholeView = (duration: number): View => ({ duration, from: 0, to: duration });

export function timeToX(v: View, plot: Plot, t: number): number {
  return plot.left + ((t - v.from) / span(v)) * plot.width;
}

/** The time at `x`, kept inside the recording. */
export function xToTime(v: View, plot: Plot, x: number): number {
  return clamp(v.from + ((x - plot.left) / plot.width) * span(v), 0, v.duration);
}

/** A window of `length` seconds from `from`, moved and shortened as needed to lie in the recording. */
export function windowAt(duration: number, from: number, length: number): View {
  const len = clamp(length, Math.min(MIN_SPAN, duration), duration);
  const start = clamp(from, 0, duration - len);
  return { duration, from: start, to: len === duration ? duration : start + len };
}

/** `factor` > 1 zooms in. The time `t` stays at the same pixel unless the recording ends there. */
export function zoomAt(v: View, factor: number, t: number): View {
  const length = clamp(span(v) / factor, Math.min(MIN_SPAN, v.duration), v.duration);
  const fraction = (t - v.from) / span(v);
  return windowAt(v.duration, t - fraction * length, length);
}

export function scrollBy(v: View, seconds: number): View {
  return windowAt(v.duration, v.from + seconds, span(v));
}

/** Fill the view with a range, leaving a margin on each side. */
export function zoomToRange(v: View, r: Range, margin = 0.05): View {
  const pad = (r.to - r.from) * margin;
  return windowAt(v.duration, r.from - pad, r.to - r.from + 2 * pad);
}

/** Scroll as little as possible so that `t` is visible. */
export function reveal(v: View, t: number): View {
  if (t < v.from) return scrollBy(v, t - v.from);
  if (t > v.to) return scrollBy(v, t - v.to);
  return v;
}

/** During playback: turn the page when the playhead leaves the view. */
export function followPlayhead(v: View, t: number): View {
  return t < v.from || t > v.to ? windowAt(v.duration, t, span(v)) : v;
}

export function orderedRange(a: number, b: number): Range {
  return a <= b ? { from: a, to: b } : { from: b, to: a };
}

export function clampRange(r: Range, duration: number): Range {
  return { from: clamp(r.from, 0, duration), to: clamp(r.to, 0, duration) };
}

/** The candidate nearest to `t` within `tolerance` seconds, otherwise `t`. */
export function snap(t: number, candidates: Iterable<number>, tolerance: number): number {
  let best = t;
  let distance = tolerance;
  for (const c of candidates) {
    const d = Math.abs(c - t);
    if (d <= distance) {
      best = c;
      distance = d;
    }
  }
  return best;
}

export function secondsPerPixel(v: View, plot: Plot): number {
  return span(v) / plot.width;
}

/** Which edge of a selection lies within `tolerance` pixels of `x`. The nearer edge wins. */
export function edgeAt(v: View, plot: Plot, r: Range, x: number, tolerance: number): "from" | "to" | null {
  if (r.from === r.to) return null;
  const a = Math.abs(timeToX(v, plot, r.from) - x);
  const b = Math.abs(timeToX(v, plot, r.to) - x);
  if (Math.min(a, b) > tolerance) return null;
  return a < b ? "from" : "to";
}

/** The smallest 1, 2 or 5 times a power of ten that is at least `x`. */
export function niceStep(x: number): number {
  const power = 10 ** Math.floor(Math.log10(x));
  for (const m of [1, 2, 5]) if (m * power >= x * (1 - 1e-9)) return m * power;
  return 10 * power;
}

export interface Ticks {
  step: number;
  /** Digits after the decimal point that the labels need. */
  digits: number;
  values: number[];
}

/** Round values from `lo` to `hi`, at least `minStep` apart. */
export function ticks(lo: number, hi: number, minStep: number): Ticks {
  const step = niceStep(minStep);
  const digits = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  const values: number[] = [];
  for (let i = Math.ceil(lo / step - 1e-9); i * step <= hi + step * 1e-9; i++) {
    values.push(Number((i * step).toFixed(digits)));
  }
  return { step, digits, values };
}
