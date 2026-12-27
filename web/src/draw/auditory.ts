// What can be drawn instead of the spectrogram: bark and mel spectrograms, cochleagram and MFCC.
import type { AuditorySettings, Axis, FormantData, MfccSettings, RecordingInfo } from "../engine/types";
import { engine } from "../engine-instance";
import { fixed } from "../format";
import { type Plot, type View, timeToX } from "../view/timeline";
import type { Context2D } from "./canvas";
import { type Theme, rgb } from "./theme";
import { type Tile, TileCache } from "./tiles";

export type OtherPicture = AuditorySettings | ({ kind: "mfcc" } & MfccSettings);

/** A piece of the picture: rows from the bottom up. */
interface Piece {
  time: Axis;
  bands: Axis;
  /** Centre of each band in Hz; empty where the rows are no frequencies. */
  hertz: ArrayLike<number>;
  unit: string;
  /** Of a frame, first row first; `stride` from one frame to the next. */
  values: ArrayLike<number>;
  stride: number;
  /** The values for the lightest and the darkest shade; null: `darkest` less the dynamic range. */
  lightest: number | null;
  darkest: number;
}

export const auditoryTiles = new TileCache<Piece>(400);

export interface OtherSource {
  info: RecordingInfo;
  settings: OtherPicture;
}
const FRAMES = 256;

/** All rows of the picture, in the numbers of its axis. */
export const rowsOf = (p: Piece) => ({ lo: p.bands.x1 - p.bands.dx / 2, hi: p.bands.x1 + (p.bands.nx - 0.5) * p.bands.dx });

async function mfccPiece({ info, settings }: OtherSource): Promise<Piece> {
  const { axis, coefficients, values } = await engine.mfcc(info.id, settings as MfccSettings, "picture");
  // Without the energy. The first coefficients are far larger than the last ones, so each has its own shades: grey is 0.
  const stride = coefficients + 1;
  const most = new Float64Array(stride);
  for (let i = 0; i < values.length; i++) most[i % stride] = Math.max(most[i % stride]!, Math.abs(values[i]!));
  const shares = values.map((v, i) => v / (most[i % stride] || 1));
  return {
    time: axis,
    bands: { xmin: 0.5, xmax: coefficients + 0.5, nx: coefficients, dx: 1, x1: 1 },
    hertz: [],
    unit: "",
    values: shares.subarray(1),
    stride,
    lightest: -1,
    darkest: 1,
  };
}

function tilesOf(source: OtherSource, from: number, to: number): Tile<Piece>[] {
  const { info, settings } = source;
  const key = `${info.id}/${JSON.stringify(settings)}`;
  if (settings.kind === "mfcc") return [{ key, load: () => mfccPiece(source) }];
  const size = FRAMES * settings.timeStep;
  const last = Math.max(0, Math.ceil(info.duration / size) - 1);
  const tiles: Tile<Piece>[] = [];
  for (let i = Math.max(0, Math.floor(from / size)); i <= Math.min(last, Math.floor(to / size)); i++) {
    tiles.push({
      key: `${key}/${i}`,
      load: async () => {
        const a = await engine.auditorySpectrogram(info.id, settings, i * size, Math.min((i + 1) * size, info.duration), `${key}/${i}`);
        return { time: a.time, bands: a.bands, hertz: a.hertz, unit: a.unit === "phon" ? "bark" : a.scale, values: a.values, stride: a.bands.nx, lightest: null, darkest: a.maximum };
      },
    });
  }
  return tiles;
}

export function loadOther(source: OtherSource, view: View): void {
  const margin = (view.to - view.from) / 2;
  auditoryTiles.want([...tilesOf(source, view.from, view.to), ...tilesOf(source, view.from - margin, view.to + margin)]);
}
export const otherError = (source: OtherSource, view: View): string | null =>
  tilesOf(source, view.from, view.to).map((t) => auditoryTiles.error(t.key)).find((e) => e !== null) ?? null;

/** Any piece that is there, for its axis. */
export const pieceOf = (source: OtherSource, view: View): Piece | null =>
  tilesOf(source, view.from, view.to).map((t) => auditoryTiles.get(t.key)).find((p) => p !== undefined) ?? null;

const pictures = new WeakMap<Piece, { key: string; images: HTMLCanvasElement[] }>();
/** No canvas may be much wider. */
const WIDEST = 8192;

function shaded(p: Piece, range: number, theme: Theme): HTMLCanvasElement[] {
  const key = [range, theme.bg, theme.ink].join();
  const known = pictures.get(p);
  if (known?.key === key) return known.images;
  const [light, dark] = [rgb(theme.bg), rgb(theme.ink)];
  const low = p.lightest ?? p.darkest - range;
  const rows = p.bands.nx;
  const images: HTMLCanvasElement[] = [];
  for (let first = 0; first < p.time.nx; first += WIDEST) {
    const width = Math.min(WIDEST, p.time.nx - first);
    const image = document.createElement("canvas");
    [image.width, image.height] = [width, rows];
    const g = image.getContext("2d")!;
    const pixels = g.createImageData(width, rows);
    for (let b = 0; b < rows; b++) {
      for (let f = 0; f < width; f++) {
        const v = Math.min(1, Math.max(0, (p.values[(first + f) * p.stride + b]! - low) / (p.darkest - low)));
        const k = 4 * ((rows - 1 - b) * width + f);
        for (const c of [0, 1, 2] as const) pixels.data[k + c] = Math.round(light[c] + (dark[c] - light[c]) * v);
        pixels.data[k + 3] = 255;
      }
    }
    g.putImageData(pixels, 0, 0);
    images.push(image);
  }
  pictures.set(p, { key, images });
  return images;
}

export function drawOther(g: Context2D, source: OtherSource, range: number, view: View, plot: Plot, height: number, theme: Theme): boolean {
  let some = false;
  g.save();
  g.beginPath();
  g.rect(plot.left, 0, plot.width, height);
  g.clip();
  g.imageSmoothingEnabled = false;
  const ratio = g.getTransform().a;
  const whole = (x: number) => Math.round(x * ratio) / ratio;
  for (const t of tilesOf(source, view.from, view.to)) {
    const p = auditoryTiles.get(t.key);
    if (!p?.time.nx) continue;
    some = true;
    shaded(p, range, theme).forEach((image, i) => {
      const at = (frame: number) => whole(timeToX(view, plot, p.time.x1 + (frame - 0.5) * p.time.dx));
      const [from, to] = [at(i * WIDEST), at(i * WIDEST + image.width)];
      if (to >= plot.left && from <= plot.left + plot.width) g.drawImage(image, from, 0, to - from, height);
    });
  }
  g.restore();
  return some;
}

/** Hz to the rows of the picture, as a share of its height from the bottom; NaN outside. */
function shareOf(p: Piece): (hz: number) => number {
  const { hertz, bands } = p;
  const n = bands.nx;
  return (hz) => {
    if (!hertz.length || hz < 0) return NaN;
    let i = 1;
    while (i < n - 1 && hertz[i]! < hz) i++;
    const row = i - 1 + (hz - hertz[i - 1]!) / (hertz[i]! - hertz[i - 1]!);
    return (row + 0.5) / n;
  };
}

const moved = new WeakMap<FormantData, { hertz: ArrayLike<number>; data: FormantData }>();
/** Formants at their places in the picture: 0 is its bottom and 1 its top. */
export function placed(d: FormantData, p: Piece): FormantData {
  const known = moved.get(d);
  // Every piece of one picture has the same bands.
  if (known && known.hertz.length === p.hertz.length && known.hertz[0] === p.hertz[0] && known.hertz[1] === p.hertz[1]) return known.data;
  const share = shareOf(p);
  const data = { ...d, hz: d.hz.map(share) };
  moved.set(d, { hertz: p.hertz, data });
  return data;
}

/** What lies at a height in the picture, in words. */
export function readAt(p: Piece, share: number): string | null {
  if (share < 0 || share > 1) return null;
  const { lo, hi } = rowsOf(p);
  const row = lo + share * (hi - lo);
  if (!p.hertz.length) return `coefficient ${Math.min(p.bands.nx, Math.max(1, Math.round(row)))}`;
  const at = Math.min(Math.max(share * p.bands.nx - 0.5, 0), p.bands.nx - 1);
  const i = Math.min(Math.floor(at), p.bands.nx - 2);
  const hz = p.hertz[i]! + (at - i) * (p.hertz[i + 1]! - p.hertz[i]!);
  return `${fixed(row, p.unit === "bark" ? 1 : 0)} ${p.unit}, ${fixed(hz, 0)} Hz`;
}
