// The spectrogram picture: tiles of frames, joined into one image that is only moved and scaled while scrolling.
import type { RecordingInfo, SpectrogramData, SpectrogramSettings } from "../engine/types";
import { engine } from "../engine-instance";
import { type Plot, type View, span, timeToX } from "../view/timeline";
import type { Context2D } from "./canvas";
import { type Theme, rgb } from "./theme";
import { type Tile, TileCache } from "./tiles";

const FRAMES = 256;
/** As in Praat's picture: higher frequencies are drawn stronger by this much. */
const PRE_EMPHASIS = 6;
const FINEST = 0.00025;

export const spectrogramTiles = new TileCache<SpectrogramData>(120);

export interface SpectrogramSource {
  info: RecordingInfo;
  settings: SpectrogramSettings;
}

const stepFor = (secondsPerPixel: number, settings: SpectrogramSettings) =>
  FINEST * 2 ** Math.max(0, Math.floor(Math.log2(Math.max(secondsPerPixel * 1.5, settings.windowLength / 16) / FINEST)));

const coarseStep = ({ info, settings }: SpectrogramSource) => stepFor(info.duration / 1000, settings);

function tile({ info, settings }: SpectrogramSource, step: number, i: number): Tile<SpectrogramData> {
  const key = [info.id, settings.windowShape, settings.windowLength, settings.maxFrequency, settings.frequencyStep, step, i].join("/");
  return {
    key,
    load: () =>
      engine.spectrogram(info.id, { ...settings, timeStep: step }, i * FRAMES * step, Math.min((i + 1) * FRAMES * step, info.duration), key),
  };
}

function tilesFor(source: SpectrogramSource, step: number, from: number, to: number): Tile<SpectrogramData>[] {
  const size = FRAMES * step;
  const last = Math.ceil(source.info.duration / size) - 1;
  const tiles = [];
  for (let i = Math.max(0, Math.floor(from / size)); i <= Math.min(last, Math.floor(to / size)); i++) tiles.push(tile(source, step, i));
  return tiles;
}

/** `pixels`: width of the plot in device pixels. */
export function loadSpectrogram(source: SpectrogramSource, view: View, pixels: number): void {
  const step = stepFor(span(view) / pixels, source.settings);
  const margin = span(view) / 2;
  spectrogramTiles.want([
    ...tilesFor(source, coarseStep(source), 0, source.info.duration),
    ...tilesFor(source, step, view.from, view.to),
    ...tilesFor(source, step, view.from - margin, view.to + margin),
  ]);
}

/** Why there is no picture, if the engine refuses these settings. */
export const spectrogramError = (source: SpectrogramSource): string | null => spectrogramTiles.error(tile(source, coarseStep(source), 0).key);

const emphasis = (hz: number) => PRE_EMPHASIS * Math.log2(Math.max(hz, 1) / 1000);

const maxima = new WeakMap<SpectrogramData, number>();
/** The strongest point of a tile as drawn, in dB. */
export function strongest(data: SpectrogramData): number {
  let m = maxima.get(data);
  if (m === undefined) {
    m = -Infinity;
    const { nx, x1, dx } = data.frequency;
    for (let b = 0; b < nx; b++) {
      const lift = emphasis(x1 + b * dx);
      for (let i = b; i < data.db.length; i += nx) m = Math.max(m, data.db[i]! + lift);
    }
    maxima.set(data, m);
  }
  return m;
}

/** The strongest point of the whole recording, so that the shading does not depend on the zoom. */
function maximum(source: SpectrogramSource): number | null {
  let max = 0;
  for (const t of tilesFor(source, coarseStep(source), 0, source.info.duration)) {
    const data = spectrogramTiles.get(t.key);
    if (!data) return null;
    max = Math.max(max, strongest(data));
  }
  return max;
}

const pictures = new WeakMap<SpectrogramData, { key: string; image: HTMLCanvasElement }>();

/** One tile in shades from the background to the text colour, one pixel per frame and frequency bin. */
export function shaded(data: SpectrogramData, max: number, range: number, theme: Theme): HTMLCanvasElement {
  const key = [max, range, theme.bg, theme.ink].join();
  const known = pictures.get(data);
  if (known?.key === key) return known.image;
  const { nx } = data.time;
  const bins = data.frequency.nx;
  const image = document.createElement("canvas");
  image.width = nx;
  image.height = bins;
  const g = image.getContext("2d")!;
  const [light, dark] = [rgb(theme.bg), rgb(theme.ink)];
  // The pixels as numbers: alpha, blue, green, red from the highest byte (every current browser is little-endian).
  const shades = Uint32Array.from({ length: 256 }, (_, i) => {
    const mix = (c: 0 | 1 | 2) => Math.round(light[c] + ((dark[c] - light[c]) * i) / 255);
    return ((255 << 24) | (mix(2) << 16) | (mix(1) << 8) | mix(0)) >>> 0;
  });
  const pixels = g.createImageData(nx, bins);
  const out = new Uint32Array(pixels.data.buffer);
  for (let b = 0; b < bins; b++) {
    const lift = emphasis(data.frequency.x1 + b * data.frequency.dx) - max;
    const row = (bins - 1 - b) * nx;
    for (let f = 0; f < nx; f++) {
      const v = 1 + (data.db[f * bins + b]! + lift) / range;
      out[row + f] = shades[v <= 0 ? 0 : v >= 1 ? 255 : Math.round(v * 255)]!;
    }
  }
  g.putImageData(pixels, 0, 0);
  pictures.set(data, { key, image });
  return image;
}

/** False when nothing can be drawn yet. */
export function drawSpectrogram(g: Context2D, source: SpectrogramSource, range: number, view: View, plot: Plot, height: number, theme: Theme): boolean {
  const max = maximum(source);
  if (max === null) return false;
  const top = source.settings.maxFrequency;
  const ratio = g.getTransform().a;
  const whole = (x: number) => Math.round(x * ratio) / ratio;
  /** Draws the loaded tiles; their edges lie on whole device pixels, so that no seam shows. */
  const paint = (tiles: Tile<SpectrogramData>[]) => {
    for (const t of tiles) {
      const data = spectrogramTiles.get(t.key);
      if (!data?.time.nx) continue;
      const { time, frequency } = data;
      const from = whole(timeToX(view, plot, time.x1 - time.dx / 2));
      const to = whole(timeToX(view, plot, time.x1 + (time.nx - 0.5) * time.dx));
      const y = height * (1 - (frequency.x1 + (frequency.nx - 0.5) * frequency.dx) / top);
      g.drawImage(shaded(data, max, range, theme), from, y, to - from, (height * frequency.nx * frequency.dx) / top);
    }
  };
  g.save();
  g.beginPath();
  g.rect(plot.left, 0, plot.width, height);
  g.clip();
  g.imageSmoothingEnabled = true;
  g.imageSmoothingQuality = "low";
  const coarse = coarseStep(source);
  const step = stepFor(span(view) / (plot.width * ratio), source.settings);
  const fine = tilesFor(source, step, view.from, view.to);
  // The coarse picture of the whole recording fills in until the fine tiles arrive.
  if (step !== coarse && !fine.every((t) => spectrogramTiles.get(t.key))) paint(tilesFor(source, coarse, view.from, view.to));
  paint(fine);
  g.restore();
  return true;
}
