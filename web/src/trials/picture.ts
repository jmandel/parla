// Drawing one trial: waveform, spectrogram, formant tracks.
import { DYNAMIC_RANGE } from "../doc/doc";
import type { Context2D } from "../draw/canvas";
import { shaded, strongest } from "../draw/spectrogram";
import type { Theme } from "../draw/theme";
import type { SpectrogramData } from "../engine/types";
import { type Plot, type View, span, timeToX } from "../view/timeline";
import type { Tracks } from "./engine/types";

export function clip(g: Context2D, plot: Plot, height: number, draw: () => void): void {
  g.save();
  g.beginPath();
  g.rect(plot.left, 0, plot.width, height);
  g.clip();
  draw();
  g.restore();
}

/** `typical`: the strongest point of a typical trial. Quieter trials are drawn lighter, louder ones as if they were typical. */
export function drawSound(g: Context2D, data: SpectrogramData, typical: number, top: number, view: View, plot: Plot, height: number, theme: Theme): void {
  const { time, frequency } = data;
  if (!time.nx) return;
  const image = shaded(data, Math.max(0, typical, strongest(data)), DYNAMIC_RANGE, theme);
  const x = timeToX(view, plot, time.x1 - time.dx / 2);
  const right = timeToX(view, plot, time.x1 + (time.nx - 0.5) * time.dx);
  const low = frequency.x1 - frequency.dx / 2;
  const high = low + frequency.nx * frequency.dx;
  clip(g, plot, height, () => {
    g.imageSmoothingEnabled = true;
    g.drawImage(image, x, height * (1 - high / top), right - x, (height * (high - low)) / top);
  });
}

export function drawWave(g: Context2D, samples: Float32Array, rate: number, scale: number, view: View, plot: Plot, height: number, colour: string): void {
  const ratio = g.getTransform().a;
  const columns = Math.round(plot.width * ratio);
  const each = (span(view) * rate) / columns;
  const y = (v: number) => (height / 2) * (1 - (v / scale) * 0.95);
  g.fillStyle = colour;
  for (let c = 0; c < columns; c++) {
    const a = Math.max(0, Math.floor(view.from * rate + c * each));
    const b = Math.min(samples.length, Math.max(a + 1, Math.ceil(view.from * rate + (c + 1) * each)));
    if (a >= b) continue;
    let lo = Infinity;
    let hi = -Infinity;
    for (let i = a; i < b; i++) {
      const v = samples[i]!;
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    g.fillRect(plot.left + c / ratio, y(hi), 1 / ratio, Math.max(1 / ratio, y(lo) - y(hi)));
  }
}

const FORMANTS = ["f1", "f2", "f3"] as const;

/** Calls `visit` for the frames from `from` to `to` seconds. */
function frames(t: Tracks, row: number, name: (typeof FORMANTS)[number], from: number, to: number, visit: (time: number, hz: number) => void): void {
  const { nx, x1, dx } = t.axis;
  const values = t[name];
  for (let i = Math.max(0, Math.ceil((from - x1) / dx - 1e-6)); i < nx && x1 + i * dx <= to + 1e-9; i++) visit(x1 + i * dx, values[row * nx + i]!);
}

export interface TrackStyle {
  /** The vowel. Outside it, the track is drawn thin. */
  onset: number | null;
  offset: number | null;
  top: number;
  small?: boolean;
}

/** Dots, joined where they follow one another, so that a jump shows as a steep line. */
export function drawTracks(g: Context2D, t: Tracks, order: number, style: TrackStyle, view: View, plot: Plot, height: number, theme: Theme): void {
  const row = Math.max(0, t.orders.indexOf(order));
  const y = (hz: number) => height * (1 - hz / style.top);
  const [a, b] = [style.onset ?? Infinity, style.offset ?? -Infinity];
  const inside = new Path2D();
  const dots = new Path2D();
  const outside = new Path2D();
  const apart = (t.axis.dx / span(view)) * plot.width;
  const r = style.small ? 1.3 : Math.min(2.6, 1.2 + apart * 0.15);
  for (const f of FORMANTS) {
    let last: { x: number; y: number; inside: boolean } | null = null;
    frames(t, row, f, view.from - t.axis.dx, view.to + t.axis.dx, (time, hz) => {
      if (Number.isNaN(hz)) return void (last = null);
      const p = { x: timeToX(view, plot, time), y: y(hz), inside: time >= a - 1e-9 && time <= b + 1e-9 };
      if (p.inside) {
        dots.moveTo(p.x + r, p.y);
        dots.arc(p.x, p.y, r, 0, 2 * Math.PI);
        if (last?.inside) {
          inside.moveTo(last.x, last.y);
          inside.lineTo(p.x, p.y);
        }
      } else outside.rect(p.x - 0.7, p.y - 0.7, 1.4, 1.4);
      last = p;
    });
  }
  clip(g, plot, height, () => {
    g.lineJoin = g.lineCap = "round";
    g.fillStyle = theme.formant;
    g.globalAlpha = 0.75;
    g.fill(outside);
    g.globalAlpha = 1;
    g.strokeStyle = theme.halo;
    g.lineWidth = 2 * r + 1.6;
    g.stroke(inside);
    g.lineWidth = 1.6;
    g.stroke(dots);
    g.strokeStyle = theme.formant;
    g.lineWidth = style.small ? 1.2 : 1.5;
    g.stroke(inside);
    g.fill(dots);
  });
}

/** F1 and F2 of another trial as a thin line, moved so that the vowels begin together. */
export function drawOther(g: Context2D, t: Tracks, vowel: { onset: number; offset: number }, onset: number, top: number, view: View, plot: Plot, height: number, theme: Theme): void {
  const path = new Path2D();
  for (const f of ["f1", "f2"] as const) {
    let open = false;
    frames(t, 0, f, vowel.onset, vowel.offset, (time, hz) => {
      if (Number.isNaN(hz)) return void (open = false);
      const x = timeToX(view, plot, time - vowel.onset + onset);
      if (open) path.lineTo(x, height * (1 - hz / top));
      else path.moveTo(x, height * (1 - hz / top));
      open = true;
    });
  }
  clip(g, plot, height, () => {
    g.strokeStyle = theme.halo;
    g.lineWidth = 2.4;
    g.globalAlpha = 0.55;
    g.stroke(path);
    g.globalAlpha = 1;
    g.strokeStyle = theme.accent;
    g.lineWidth = 0.9;
    g.stroke(path);
  });
}

/** Thin lines at the vowel's edges, for small pictures. */
export function drawEdges(g: Context2D, times: (number | null)[], view: View, plot: Plot, height: number, theme: Theme): void {
  g.fillStyle = theme.accent;
  for (const t of times) if (t !== null && t >= view.from && t <= view.to) g.fillRect(Math.round(timeToX(view, plot, t)) - 0.5, 0, 1.5, height);
}

/** The part of a trial to show for its vowel: a little on both sides. */
export function around(onset: number | null, offset: number | null, sound: { from: number; to: number }, duration: number, margin: number): View {
  const [a, b] = onset !== null && offset !== null ? [onset - margin, offset + margin] : [sound.from, sound.to];
  const from = Math.max(0, a);
  return { duration, from, to: Math.max(from + 0.05, Math.min(duration, b)) };
}
