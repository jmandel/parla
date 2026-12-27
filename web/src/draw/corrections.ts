// What shows that something was corrected by hand, and what can be chosen instead.
import type { PitchCandidates, PitchData, PulseData } from "../engine/types";
import { type Plot, type View, timeToX } from "../view/timeline";
import type { Context2D } from "./canvas";
import type { Theme } from "./theme";
import { type Scale, yOf } from "./tracks";

function inside(g: Context2D, plot: Plot, height: number, draw: () => void): void {
  g.save();
  g.beginPath();
  g.rect(plot.left, 0, plot.width, height);
  g.clip();
  draw();
  g.restore();
}

/** Every voiced candidate as a dot; the stronger, the larger and darker. */
export function drawCandidates(g: Context2D, c: PitchCandidates, scale: Scale, view: View, plot: Plot, height: number, theme: Theme): void {
  inside(g, plot, height, () => {
    g.fillStyle = theme.ink;
    for (let i = 0; i < c.axis.nx; i++) {
      const x = timeToX(view, plot, c.axis.x1 + i * c.axis.dx);
      for (let k = c.starts[i]!; k < c.starts[i + 1]!; k++) {
        const hz = c.hz[k]!;
        if (!hz || hz > scale.hi) continue;
        const strength = Math.min(1, c.strength[k]!);
        g.globalAlpha = 0.25 + 0.6 * strength;
        g.beginPath();
        g.arc(x, yOf(scale, height, hz), 1.1 + 1.7 * strength, 0, 2 * Math.PI);
        g.fill();
      }
    }
  });
}

/** Over the contour: a light core in its line where a person or a command changed it, and a mark at the bottom for frames made voiceless. */
export function drawCorrected(g: Context2D, d: PitchData & { edited?: Uint8Array }, scale: Scale, view: View, plot: Plot, height: number, theme: Theme): void {
  const { edited, axis, hz } = d;
  if (!edited) return;
  inside(g, plot, height, () => {
    const half = Math.max(2, ((axis.dx / (view.to - view.from)) * plot.width) / 2);
    g.lineWidth = 1.2;
    for (let i = 0; i < axis.nx; i++) {
      if (!edited[i]) continue;
      const x = timeToX(view, plot, axis.x1 + i * axis.dx);
      if (x < plot.left - half || x > plot.left + plot.width + half) continue;
      const v = hz[i]!;
      const y = Number.isNaN(v) ? height - 5 : yOf(scale, height, v);
      g.fillStyle = theme.pitch;
      g.fillRect(x - half, y - 3, 2 * half, 6);
      g.fillStyle = theme.bg;
      g.fillRect(x - half, y - 1.25, 2 * half, 2.5);
    }
  });
}

/** Over the waveform: measured pulses as thin lines, added ones with a head, removed ones broken and pale. */
export function drawPulses(g: Context2D, d: PulseData, view: View, plot: Plot, height: number, theme: Theme): void {
  inside(g, plot, height, () => {
    const line = (t: number, width: number) => g.fillRect(Math.round(timeToX(view, plot, t)) - width / 2, 0, width, height);
    d.times.forEach((t, i) => {
      g.fillStyle = theme.pitch;
      line(t, d.added[i] ? 2 : 1);
      if (!d.added[i]) return;
      const x = timeToX(view, plot, t);
      g.beginPath();
      g.moveTo(x - 5, 0);
      g.lineTo(x + 5, 0);
      g.lineTo(x, 8);
      g.fill();
    });
    g.fillStyle = theme.muted;
    for (const t of d.removed) {
      const x = Math.round(timeToX(view, plot, t)) - 0.5;
      for (let y = 0; y < height; y += 7) g.fillRect(x, y, 1.5, 3);
    }
  });
}

/** The candidate nearest to a place in the picture, within a distance in pixels. */
export function candidateAt(c: PitchCandidates, scale: Scale, view: View, plot: Plot, height: number, x: number, y: number, reach: number): { frame: number; candidate: number } | null {
  let best: { frame: number; candidate: number } | null = null;
  let distance = reach;
  for (let i = 0; i < c.axis.nx; i++) {
    const dx = timeToX(view, plot, c.axis.x1 + i * c.axis.dx) - x;
    if (Math.abs(dx) > reach) continue;
    for (let k = c.starts[i]!; k < c.starts[i + 1]!; k++) {
      const hz = c.hz[k]!;
      if (!hz || hz > scale.hi) continue;
      const d = Math.hypot(dx, yOf(scale, height, hz) - y);
      if (d < distance) [best, distance] = [{ frame: c.first + i, candidate: k - c.starts[i]! }, d];
    }
  }
  return best;
}
