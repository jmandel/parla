// Lines, dots, labels and axes drawn over or beside the signals.
import type { AnnotationTier, Axis, FormantData, IntensityData, Interval, PitchData, TierPoint } from "../engine/types";
import { type Plot, type View, niceStep, span, ticks, timeToX } from "../view/timeline";
import type { Context2D, Layout, Size } from "./canvas";
import type { Theme } from "./theme";

export interface Scale {
  lo: number;
  hi: number;
}

const FONT = 'system-ui, "Segoe UI", Roboto, "Noto Sans", sans-serif';
export const setFont = (g: Context2D, size: number) => {
  g.font = `${size}px ${FONT}`;
};

/** Round limits around the values, at least `least` apart. */
export function scaleAround(values: Iterable<number>, least: number): Scale | null {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  if (lo > hi) return null;
  const missing = Math.max(0, least - (hi - lo)) / 2;
  const step = niceStep((hi - lo + 2 * missing) / 8);
  const bottom = Math.max(0, Math.floor((lo - missing) / step) * step);
  return { lo: bottom, hi: Math.ceil((hi + missing) / step) * step };
}

export const intensityScale = (d: IntensityData): Scale | null => {
  let max = -Infinity;
  for (const v of d.db) if (v > max) max = v;
  if (!Number.isFinite(max)) return null;
  const hi = Math.ceil(max / 10) * 10;
  return { lo: hi - 60, hi };
};

export const yOf = (s: Scale, height: number, v: number) => height * (1 - (v - s.lo) / (s.hi - s.lo));

const framesIn = (a: Axis, v: View): [number, number] => [
  Math.max(0, Math.floor((v.from - a.x1) / a.dx) - 1),
  Math.min(a.nx, Math.ceil((v.to - a.x1) / a.dx) + 2),
];

function clipped(g: Context2D, plot: Plot, height: number, draw: () => void): void {
  g.save();
  g.beginPath();
  g.rect(plot.left, 0, plot.width, height);
  g.clip();
  draw();
  g.restore();
}

const framesPerPixel = (a: Axis, view: View, plot: Plot) => span(view) / plot.width / a.dx;
/** From this many frames per pixel, a line is drawn as columns. */
const DENSE = 3;

/** A line through the defined values, broken where there are none. */
function curve(a: Axis, values: ArrayLike<number>, scale: Scale, view: View, plot: Plot, height: number): Path2D {
  const path = new Path2D();
  const [from, to] = framesIn(a, view);
  let open = false;
  for (let i = from; i < to; i++) {
    const v = values[i]!;
    if (Number.isNaN(v)) {
      open = false;
      continue;
    }
    const x = timeToX(view, plot, a.x1 + i * a.dx);
    // Digital silence lies far below the picture; a line to there would only cost time.
    const y = Math.min(Math.max(yOf(scale, height, v), -10), height + 10);
    if (open) path.lineTo(x, y);
    else {
      path.moveTo(x, y);
      // A single voiced frame is still visible.
      path.lineTo(x + 0.01, y);
    }
    open = true;
  }
  return path;
}

/** The same line with many frames per pixel: a column from the lowest to the highest value in each. Stroking it would take far longer. */
function columns(g: Context2D, a: Axis, values: ArrayLike<number>, scale: Scale, view: View, plot: Plot, height: number, colour: string, halo: string, dashed: boolean): void {
  const ends: [top: number, bottom: number][] = [];
  let previous: [number, number] | null = null;
  for (let px = 0; px < plot.width; px++) {
    const at = (x: number) => Math.ceil((view.from + (x / plot.width) * span(view) - a.x1) / a.dx);
    let [lo, hi] = [Infinity, -Infinity];
    for (let i = Math.max(0, at(px)); i < Math.min(a.nx, at(px + 1)); i++) {
      const v = values[i]!;
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    if (lo > hi) {
      previous = null;
      ends.push([NaN, NaN]);
      continue;
    }
    const y = (v: number) => Math.min(Math.max(Math.round(yOf(scale, height, v)), -10), height + 10);
    const own: [number, number] = [y(hi), y(lo)];
    // Neighbouring columns touch.
    const joined: [number, number] = previous ? [Math.min(own[0], previous[1]), Math.max(own[1], previous[0])] : own;
    previous = own;
    ends.push(dashed && px % 11 > 7 ? [NaN, NaN] : joined);
  }
  for (const [margin, fill] of [[2, halo], [0.5, colour]] as const) {
    g.fillStyle = fill;
    ends.forEach(([top, bottom], px) => {
      if (!Number.isNaN(top)) g.fillRect(plot.left + px, top - margin, 1, bottom - top + 2 * margin);
    });
  }
}

/** Thinner lines when many frames share a pixel. */
const weight = (a: Axis, view: View, plot: Plot, full: number) => Math.min(full, 1 + ((a.dx / span(view)) * plot.width) * (full - 1));

export function haloed(g: Context2D, path: Path2D, colour: string, halo: string, width: number, dash: number[] = []): void {
  g.lineCap = "round";
  g.lineJoin = "round";
  g.strokeStyle = halo;
  g.lineWidth = width * 2;
  g.stroke(path);
  g.lineCap = dash.length ? "butt" : "round";
  g.setLineDash(dash);
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke(path);
  g.setLineDash([]);
}

function line(g: Context2D, a: Axis, values: ArrayLike<number>, scale: Scale, view: View, plot: Plot, height: number, colour: string, theme: Theme, width: number, dash?: number[]): void {
  clipped(g, plot, height, () => {
    if (framesPerPixel(a, view, plot) >= DENSE) columns(g, a, values, scale, view, plot, height, colour, theme.halo, !!dash);
    else haloed(g, curve(a, values, scale, view, plot, height), colour, theme.halo, weight(a, view, plot, width), dash);
  });
}

export const drawPitch = (g: Context2D, d: PitchData, scale: Scale, view: View, plot: Plot, height: number, theme: Theme) =>
  line(g, d.axis, d.hz, scale, view, plot, height, theme.pitch, theme, 2.5);

export const drawIntensity = (g: Context2D, d: IntensityData, scale: Scale, view: View, plot: Plot, height: number, theme: Theme) =>
  line(g, d.axis, d.db, scale, view, plot, height, theme.intensity, theme, 1.75, [7, 4]);

/** Frames more than 30 dB below the loudest frame of the recording get no dots, so that pauses stay empty. */
const FORMANT_RANGE = 10 ** (30 / 10);
const loudest = new WeakMap<FormantData, number>();
function faintest(d: FormantData): number {
  let max = loudest.get(d);
  if (max === undefined) {
    max = d.intensity.reduce((a, b) => Math.max(a, b), 0);
    loudest.set(d, max);
  }
  return max / FORMANT_RANGE;
}

const separate = new WeakMap<FormantData, Float64Array[]>();
/** Each track by itself, without the frames that are too faint to draw. */
function tracksOf(d: FormantData): Float64Array[] {
  let tracks = separate.get(d);
  if (!tracks) {
    const least = faintest(d);
    tracks = Array.from({ length: d.perFrame }, (_, n) =>
      Float64Array.from({ length: d.axis.nx }, (_, i) => (d.intensity[i]! < least ? NaN : d.hz[i * d.perFrame + n]!)),
    );
    separate.set(d, tracks);
  }
  return tracks;
}

/** Tracked formants: thin lines, half as wide as the pitch and lighter. */
export function drawFormantTracks(g: Context2D, d: FormantData, top: number, view: View, plot: Plot, height: number, theme: Theme): void {
  for (const track of tracksOf(d)) line(g, d.axis, track, { lo: 0, hi: top }, view, plot, height, theme.formant, theme, 1.25);
}

export function drawFormants(g: Context2D, d: FormantData, top: number, view: View, plot: Plot, height: number, theme: Theme, colour = theme.formant): void {
  const [from, to] = framesIn(d.axis, view);
  const apart = (d.axis.dx / span(view)) * plot.width;
  const r = Math.min(2.4, 0.85 + apart * 0.25);
  const least = faintest(d);
  // Small dots are squares, which are much faster to draw and look the same.
  const square = r < 1.3;
  const squares: number[] = [];
  const dots = new Path2D();
  // Zoomed out, more frames than pixels would draw the same picture slowly.
  const each = Math.max(1, Math.floor(0.8 / apart));
  for (let i = from - (from % each); i < to; i += each) {
    if (d.intensity[i]! < least) continue;
    const x = timeToX(view, plot, d.axis.x1 + i * d.axis.dx);
    for (let n = 0; n < d.perFrame; n++) {
      const hz = d.hz[i * d.perFrame + n]!;
      if (Number.isNaN(hz) || hz > top) continue;
      const y = height * (1 - hz / top);
      if (square) squares.push(x, y);
      else {
        dots.moveTo(x + r, y);
        dots.arc(x, y, r, 0, 2 * Math.PI);
      }
    }
  }
  clipped(g, plot, height, () => {
    const fill = (half: number, colour: string) => {
      g.fillStyle = colour;
      for (let i = 0; i < squares.length; i += 2) g.fillRect(squares[i]! - half, squares[i + 1]! - half, 2 * half, 2 * half);
    };
    if (square) {
      if (apart > 0.5) fill(r + 0.75, theme.halo);
      return fill(r * 0.9, colour);
    }
    g.strokeStyle = theme.halo;
    g.lineWidth = 1.5;
    g.stroke(dots);
    g.fillStyle = colour;
    g.fill(dots);
  });
}

/** Faint vertical lines at the boundaries of the current tier. */
export function drawMarks(g: Context2D, times: number[], view: View, plot: Plot, height: number, theme: Theme): void {
  g.beginPath();
  for (const t of times) {
    if (t < view.from || t > view.to) continue;
    const x = Math.round(timeToX(view, plot, t)) + 0.5;
    g.moveTo(x, 0);
    g.lineTo(x, height);
  }
  g.strokeStyle = theme.focus;
  g.lineWidth = 1;
  g.setLineDash([2, 3]);
  g.stroke();
  g.setLineDash([]);
}

function label(g: Context2D, text: string, x: number, y: number, theme: Theme, colour: string, over: boolean): void {
  if (over) {
    g.strokeStyle = theme.halo;
    g.lineWidth = 6;
    g.lineJoin = "round";
    g.strokeText(text, x, y);
  }
  g.fillStyle = colour;
  g.fillText(text, x, y);
}

/** The name of a track, inside its top left corner. */
export function drawTitle(g: Context2D, text: string, layout: Layout, theme: Theme, legend?: { text: string; mark: (x: number, y: number) => void }): void {
  setFont(g, layout.font);
  g.textAlign = "left";
  g.textBaseline = "top";
  const x = layout.left + layout.font * (layout.left ? 0.5 : 4.2);
  label(g, text, x, layout.font * 0.4, theme, theme.muted, true);
  if (!legend) return;
  // After the title: how something else in the track looks, and what it is.
  const after = x + g.measureText(text).width + layout.font * 1.5;
  legend.mark(after, layout.font * 0.9);
  label(g, legend.text, after + layout.font * 0.9, layout.font * 0.4, theme, theme.muted, true);
}

export interface AxisLabels {
  side: "left" | "right";
  scale: Scale;
  unit: string;
  colour: string;
  /** Only these values, instead of regular steps. */
  at?: number[];
}

/** Values at the side of a plot; on narrow screens they lie over its edge. */
export function drawAxis(g: Context2D, a: AxisLabels, layout: Layout, size: Size, theme: Theme): void {
  const plot = { left: layout.left, right: size.width - layout.right };
  const over = layout.left === 0;
  const f = layout.font;
  setFont(g, f * 0.92);
  g.textBaseline = "middle";
  const outward = a.side === "left" ? -1 : 1;
  const edge = a.side === "left" ? plot.left : plot.right;
  const x = over ? edge - outward * f * 0.35 : edge + outward * f * 0.5;
  g.textAlign = (a.side === "left") === over ? "left" : "right";
  const range = a.scale.hi - a.scale.lo;
  const t = a.at ? { values: a.at, digits: 0 } : ticks(a.scale.lo, a.scale.hi, (range * f * 2.4) / size.height);
  const half = f * 0.55;
  t.values.forEach((v) => {
    const y = yOf(a.scale, size.height, v);
    const top = v === t.values.at(-1);
    const text = v.toFixed(t.digits) + (top ? ` ${a.unit}` : "");
    label(g, text, x, Math.min(Math.max(y, half), size.height - half), theme, a.colour, over);
    if (!over) {
      g.fillStyle = theme.line;
      g.fillRect(outward < 0 ? edge - 4 : edge, Math.round(y) - (y >= size.height ? 1 : 0), 4, 1);
    }
  });
}

export function drawTimeAxis(g: Context2D, view: View, layout: Layout, size: Size, theme: Theme): void {
  const plot = { left: layout.left, width: size.width - layout.left - layout.right };
  setFont(g, layout.font);
  const widest = g.measureText(`${view.to.toFixed(3)} s`).width + layout.font;
  const t = ticks(view.from, view.to, (span(view) * widest) / plot.width);
  g.fillStyle = theme.line;
  g.fillRect(plot.left, 0, plot.width, 1);
  g.textBaseline = "alphabetic";
  g.textAlign = "center";
  const y = size.height - layout.font * 0.35;
  t.values.forEach((v, i) => {
    const x = timeToX(view, plot, v);
    g.fillStyle = theme.line;
    g.fillRect(Math.round(x), 0, 1, 5);
    const text = v.toFixed(t.digits) + (i === t.values.length - 1 ? " s" : "");
    const w = g.measureText(text).width / 2;
    g.fillStyle = theme.muted;
    g.fillText(text, Math.min(Math.max(x, plot.left + w), plot.left + plot.width - w), y);
  });
}

/** `text`, shortened with "…" to fit. Empty when not even that fits. */
export function fitted(g: Context2D, text: string, width: number): string {
  if (g.measureText(text).width <= width) return text;
  let [lo, hi] = [0, text.length];
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (g.measureText(`${text.slice(0, mid)}…`).width <= width) lo = mid;
    else hi = mid - 1;
  }
  return lo ? `${text.slice(0, lo)}…` : "";
}

export function drawTier(
  g: Context2D,
  tier: AnnotationTier,
  focus: { item: number; mark: number | null } | null,
  view: View,
  layout: Layout,
  size: Size,
  theme: Theme,
  /** These labels are not certain: dots under them. */
  unsure?: (v: Interval) => boolean,
): void {
  const plot = { left: layout.left, width: size.width - layout.left - layout.right };
  const h = size.height;
  g.fillStyle = theme.line;
  g.fillRect(plot.left, h - 1, plot.width, 1);
  setFont(g, layout.font * 1.08);
  g.textBaseline = "middle";
  g.textAlign = "center";
  clipped(g, plot, h, () => {
    const mark = (t: number, selected: boolean, top: number) => {
      const x = Math.round(timeToX(view, plot, t));
      g.fillStyle = selected ? theme.focus : theme.ink;
      g.fillRect(selected ? x - 2 : x - 0.5, top, selected ? 4 : 1.5, h - top);
    };
    if (tier.type === "points") {
      tier.points.forEach((p, i) => {
        if (p.time < view.from - span(view) || p.time > view.to + span(view)) return;
        const x = timeToX(view, plot, p.time);
        const selected = focus?.item === i;
        mark(p.time, selected, h * 0.68);
        label(g, p.text, x, h * 0.36, theme, selected ? theme.focus : theme.ink, true);
      });
      return;
    }
    tier.intervals.forEach((v, i) => {
      if (v.end < view.from || v.start > view.to) return;
      const a = Math.max(timeToX(view, plot, v.start), plot.left);
      const b = Math.min(timeToX(view, plot, v.end), plot.left + plot.width);
      if (focus?.item === i) {
        g.strokeStyle = theme.focus;
        g.lineWidth = 1.5;
        g.strokeRect(a + 1.5, 1.5, b - a - 3, h - 4);
      }
      if (i > 0) mark(v.start, focus?.mark === i - 1, 0);
      if (v.text && b - a > 6) {
        g.fillStyle = theme.ink;
        const text = fitted(g, v.text, b - a - 6);
        g.fillText(text, (a + b) / 2, h / 2);
        if (unsure?.(v)) {
          const half = Math.max(g.measureText(text).width / 2, 4);
          const r = Math.max(1, layout.font * 0.085);
          for (let x = -half + r; x <= half - r + 0.01; x += r * 3.2) {
            g.beginPath();
            g.arc((a + b) / 2 + x, h / 2 + layout.font * 0.78, r, 0, 2 * Math.PI);
            g.fill();
          }
        }
      }
    });
  });
}

/** From this distance in pixels on, each point of a formant is drawn; closer ones look like a line and are dragged like one. */
const APART = 9;
/** Closer than this, they are not joined. */
const LINE = 0.8;

/** Whether the points in view are far enough apart to be joined, and to be dragged. */
export const joined = (points: readonly TierPoint[], view: View, plot: Plot) =>
  points.filter((p) => p.time >= view.from && p.time <= view.to).length * LINE <= plot.width;

/** A formant that can be edited, over the spectrogram; `original` is where it was. */
export function drawFormantLine(
  g: Context2D,
  points: readonly TierPoint[],
  active: number | null,
  scale: Scale,
  view: View,
  plot: Plot,
  height: number,
  theme: Theme,
  original = false,
): void {
  const at = (p: TierPoint): [number, number] => [timeToX(view, plot, p.time), yOf(scale, height, p.value)];
  let from = points.findIndex((p) => p.time >= view.from);
  if (from < 0) from = points.length;
  let to = points.findIndex((p) => p.time > view.to);
  if (to < 0) to = points.length;
  const each = plot.width / Math.max(1, to - from);
  if (each < LINE) {
    // Joined, so many points would fill the picture; it shows dots, as the analysis does, and not all of them.
    clipped(g, plot, height, () => {
      for (const [half, colour] of [[1.6, theme.halo], [0.9, original ? theme.muted : theme.formant]] as const) {
        g.fillStyle = colour;
        for (let i = from; i < to; i += Math.ceil(LINE / each)) {
          const [x, y] = at(points[i]!);
          g.fillRect(x - half, y - half, 2 * half, 2 * half);
        }
      }
    });
    return;
  }
  const visible = points.slice(Math.max(0, from - 1), to + 1);
  if (!visible.length) return;
  clipped(g, plot, height, () => {
    const path = new Path2D();
    path.moveTo(plot.left, at(visible[0]!)[1]);
    for (const p of visible) path.lineTo(...at(p));
    path.lineTo(plot.left + plot.width, at(visible.at(-1)!)[1]);
    if (original) return haloed(g, path, theme.muted, theme.halo, 1, [4, 3]);
    haloed(g, path, theme.formant, theme.halo, 1.5);
    // Of most points: a formant that is often missing has its few points close together.
    const gaps = points.slice(from + 1, to).map((p, i) => p.time - points[from + i]!.time).sort((a, b) => a - b);
    const gap = gaps.length ? (gaps[gaps.length >> 1]! / span(view)) * plot.width : Infinity;
    points.slice(from, to).forEach((p, i) => {
      const chosen = from + i === active;
      if (gap < APART && !chosen) return;
      const [x, y] = at(p);
      g.beginPath();
      g.arc(x, y, chosen ? 5 : 3.5, 0, 2 * Math.PI);
      g.fillStyle = chosen ? theme.formant : theme.bg;
      g.fill();
      g.strokeStyle = chosen ? theme.bg : theme.formant;
      g.lineWidth = 1.5;
      g.stroke();
    });
  });
}

/** Points that can be dragged, joined by lines and constant outside them. */
export function drawPoints(
  g: Context2D,
  points: readonly TierPoint[],
  otherwise: number | null,
  scale: Scale,
  selected: (p: TierPoint, i: number) => boolean,
  view: View,
  plot: Plot,
  height: number,
  colour: string,
  theme: Theme,
): void {
  const at = (p: TierPoint): [number, number] => [timeToX(view, plot, p.time), yOf(scale, height, p.value)];
  clipped(g, plot, height, () => {
    const path = new Path2D();
    const [first, last] = [points[0], points.at(-1)];
    if (first && last) {
      path.moveTo(plot.left, at(first)[1]);
      for (const p of points) path.lineTo(...at(p));
      path.lineTo(plot.left + plot.width, at(last)[1]);
    } else if (otherwise !== null) {
      path.moveTo(plot.left, yOf(scale, height, otherwise));
      path.lineTo(plot.left + plot.width, yOf(scale, height, otherwise));
    }
    g.strokeStyle = colour;
    g.lineWidth = 1.25;
    g.stroke(path);
    const visible = points.filter((p) => p.time >= view.from && p.time <= view.to).length;
    const r = Math.min(5, Math.max(2.5, plot.width / Math.max(visible, 1) / 4));
    points.forEach((p, i) => {
      const [x, y] = at(p);
      if (x < plot.left - r || x > plot.left + plot.width + r) return;
      g.beginPath();
      g.arc(x, y, r, 0, 2 * Math.PI);
      g.fillStyle = selected(p, i) ? colour : theme.bg;
      g.fill();
      g.lineWidth = 1.5;
      g.stroke();
    });
  });
}
