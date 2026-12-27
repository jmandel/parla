// The waveform: minimum and maximum per pixel column, or the samples themselves when zoomed far in.
import type { RecordingInfo } from "../engine/types";
import { engine } from "../engine-instance";
import { type Plot, type View, span, timeToX } from "../view/timeline";
import type { Context2D } from "./canvas";
import { type Tile, TileCache } from "./tiles";

const COLUMNS = 1024;
const SAMPLES = 4096;

export const waveTiles = new TileCache<Float32Array>(400, 3);

const topLevel = (info: RecordingInfo) => Math.max(0, Math.ceil(Math.log2((info.duration * info.sampleRate) / COLUMNS)));
const peakKey = (info: RecordingInfo, channel: number, level: number, i: number) => `${info.id}/${channel}/${level}/${i}`;
const sampleKey = (info: RecordingInfo, i: number) => `${info.id}/samples/${i}`;

function peakTile(info: RecordingInfo, channel: number, level: number, i: number): Tile<Float32Array> {
  const key = peakKey(info, channel, level, i);
  return {
    key,
    load: () => {
      const total = Math.round(info.duration * info.sampleRate);
      const each = 2 ** level;
      const first = i * COLUMNS * each;
      const columns = Math.max(1, Math.min(COLUMNS, Math.floor((total - first) / each)));
      const to = Math.min(first + columns * each, total);
      return engine.peaks(info.id, channel, first / info.sampleRate, to / info.sampleRate, columns, key);
    },
  };
}

function sampleTile(info: RecordingInfo, i: number): Tile<Float32Array> {
  return {
    key: sampleKey(info, i),
    // All channels in one array, one after the other.
    load: async () => {
      const from = (i * SAMPLES) / info.sampleRate;
      const channels = await engine.samples(info.id, from, Math.min(from + SAMPLES / info.sampleRate, info.duration));
      const all = new Float32Array(SAMPLES * channels.length).fill(NaN);
      channels.forEach((c, k) => all.set(c.subarray(0, SAMPLES), k * SAMPLES));
      return all;
    },
  };
}

function plan(info: RecordingInfo, view: View, pixels: number) {
  const perPixel = (span(view) * info.sampleRate) / pixels;
  const level = Math.min(topLevel(info), Math.max(0, Math.floor(Math.log2(perPixel))));
  const size = perPixel < 1 ? SAMPLES : COLUMNS * 2 ** level;
  const total = info.duration * info.sampleRate;
  const first = Math.floor((view.from * info.sampleRate) / size);
  const last = Math.min(Math.floor((view.to * info.sampleRate) / size), Math.ceil(total / size) - 1);
  return { perPixel, level, first, last };
}

/** `pixels`: width of the plot in device pixels. */
export function loadWave(info: RecordingInfo, view: View, pixels: number): void {
  const { perPixel, level, first, last } = plan(info, view, pixels);
  const tiles: Tile<Float32Array>[] = [];
  for (let c = 0; c < info.channels; c++) tiles.push(peakTile(info, c, topLevel(info), 0));
  for (let i = first; i <= last; i++) {
    if (perPixel < 1) tiles.push(sampleTile(info, i));
    else for (let c = 0; c < info.channels; c++) tiles.push(peakTile(info, c, level, i));
  }
  waveTiles.want(tiles);
}

/** Largest absolute sample of the recording, from the coarsest tiles; null until they are loaded. */
export function amplitude(info: RecordingInfo): number | null {
  let max = 0;
  for (let c = 0; c < info.channels; c++) {
    const t = waveTiles.get(peakKey(info, c, topLevel(info), 0));
    if (!t) return null;
    for (const x of t) if (Math.abs(x) > max) max = Math.abs(x);
  }
  return max;
}

/** Minimum and maximum of samples `a` to `b`, from tiles of `level` or the finest coarser ones that are loaded. */
function extremes(info: RecordingInfo, channel: number, level: number, a: number, b: number): [number, number] | null {
  for (let l = level; l <= topLevel(info); l++) {
    const each = 2 ** l;
    const from = Math.floor(a / each);
    const to = Math.max(from + 1, Math.ceil(b / each));
    let lo = Infinity;
    let hi = -Infinity;
    for (let c = from; c < to; c++) {
      const t = waveTiles.get(peakKey(info, channel, l, Math.floor(c / COLUMNS)));
      if (!t) {
        lo = Infinity;
        break;
      }
      const k = (c % COLUMNS) * 2;
      if (k + 1 >= t.length) break;
      lo = Math.min(lo, t[k]!);
      hi = Math.max(hi, t[k + 1]!);
    }
    if (lo <= hi) return [lo, hi];
  }
  return null;
}

export function drawWave(
  g: Context2D,
  info: RecordingInfo,
  channel: number,
  view: View,
  plot: Plot,
  box: { top: number; height: number },
  scale: number,
  colour: string,
): void {
  const ratio = g.getTransform().a;
  const { perPixel, level, first, last } = plan(info, view, plot.width * ratio);
  const middle = box.top + box.height / 2;
  g.save();
  g.beginPath();
  g.rect(plot.left, box.top, plot.width, box.height);
  g.clip();
  const y = (v: number) => middle - (v / scale) * (box.height / 2) * 0.95;
  if (perPixel < 1) {
    const tiles = [];
    for (let i = first; i <= last; i++) tiles.push([i, waveTiles.get(sampleKey(info, i))] as const);
    if (tiles.every(([, t]) => t)) {
      const near = 1 / (perPixel * ratio) > 5;
      g.beginPath();
      const dots = new Path2D();
      const a = Math.max(0, Math.floor(view.from * info.sampleRate) - 2);
      const b = Math.ceil(view.to * info.sampleRate) + 2;
      for (const [i, t] of tiles) {
        for (let k = Math.max(0, a - i * SAMPLES); k < SAMPLES && i * SAMPLES + k <= b; k++) {
          const v = t![channel * SAMPLES + k]!;
          if (Number.isNaN(v)) break;
          const x = timeToX(view, plot, (i * SAMPLES + k + 0.5) / info.sampleRate);
          g.lineTo(x, y(v));
          if (near) dots.rect(x - 1.5, y(v) - 1.5, 3, 3);
        }
      }
      g.strokeStyle = g.fillStyle = colour;
      g.lineWidth = 1.25;
      g.lineJoin = "round";
      g.stroke();
      g.fill(dots);
      g.restore();
      return;
    }
  }
  const w = 1 / ratio;
  const total = info.duration * info.sampleRate;
  let previous: [number, number] | null = null;
  // Whole device pixels: many small rectangles are much faster to fill without smoothed edges.
  const whole = (v: number) => Math.round(v * ratio) / ratio;
  g.fillStyle = colour;
  for (let px = 0; px < Math.round(plot.width * ratio); px++) {
    const a = view.from * info.sampleRate + px * perPixel;
    if (a >= total) break;
    const e = extremes(info, channel, level, a, Math.min(a + perPixel, total));
    if (!e) {
      previous = null;
      continue;
    }
    // Neighbouring columns touch, so that steep slopes have no gaps.
    const lo: number = previous ? Math.min(e[0], previous[1]) : e[0];
    const hi: number = previous ? Math.max(e[1], previous[0]) : e[1];
    const top = whole(y(hi));
    g.fillRect(plot.left + px * w, top, w, Math.max(whole(y(lo)) - top, w));
    previous = e;
  }
  g.restore();
}
