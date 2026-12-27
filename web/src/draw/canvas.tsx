import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Plot } from "../view/timeline";

export type Context2D = CanvasRenderingContext2D;
export interface Size {
  width: number;
  height: number;
}
/** Draws in CSS pixels on a cleared canvas. */
export type Draw = (g: Context2D, size: Size) => void;

/** Horizontal geometry that all tracks share. `left` and `right` hold the axis labels; both are 0 on narrow screens. */
export interface Layout {
  width: number;
  left: number;
  right: number;
  /** Size of the text in canvases, following the reader's text size. */
  font: number;
}

export const plotOf = (l: Layout): Plot => ({ left: l.left, width: Math.max(1, l.width - l.left - l.right) });

export const LayoutContext = createContext<Layout>({ width: 0, left: 0, right: 0, font: 12 });
export const useLayout = () => useContext(LayoutContext);

export function layoutFor(width: number): Layout {
  const root = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const font = root * 0.75;
  const wide = width >= root * 34;
  return { width, left: wide ? Math.round(font * 5.4) : 0, right: wide ? Math.round(font * 4) : 0, font };
}

/** What each canvas shows, so that the picture export can draw it again at another resolution. */
const drawn = new WeakMap<HTMLCanvasElement, { draw: Draw; size: Size; caption?: string }>();

export function drawTo(canvas: HTMLCanvasElement, draw: Draw, size: Size, ratio: number): void {
  canvas.width = Math.round(size.width * ratio);
  canvas.height = Math.round(size.height * ratio);
  const g = canvas.getContext("2d")!;
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  draw(g, size);
}

function useRatio(): number {
  const [ratio, setRatio] = useState(() => devicePixelRatio);
  useEffect(() => {
    const m = matchMedia(`(resolution: ${ratio}dppx)`);
    const f = () => setRatio(devicePixelRatio);
    m.addEventListener("change", f);
    return () => m.removeEventListener("change", f);
  }, [ratio]);
  return ratio;
}

export function useSize(ref: { current: Element | null }): Size | null {
  const [size, setSize] = useState<Size | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const { width, height } = el.getBoundingClientRect();
      setSize((s) => (s && s.width === width && s.height === height ? s : { width, height }));
    };
    measure();
    const o = new ResizeObserver(measure);
    o.observe(el);
    return () => o.disconnect();
  }, [ref]);
  return size;
}

/** A track. It fills its box and redraws when `draw` or its size changes, before the next frame is shown. */
export function Canvas({ draw, over, className, caption }: {
  draw: Draw;
  /** Drawn above the rest in a canvas of its own, for what changes while the rest stays. */
  over?: Draw;
  className?: string;
  /** Written at the left in the exported picture, for text that is HTML on the screen. */
  caption?: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const upper = useRef<HTMLCanvasElement>(null);
  const size = useSize(box);
  const ratio = useRatio();
  const shown = size && size.width >= 1 && size.height >= 1 ? size : null;
  useLayoutEffect(() => {
    if (canvas.current && shown) drawTo(canvas.current, draw, shown, ratio);
  }, [draw, shown, ratio]);
  useLayoutEffect(() => {
    if (upper.current && over && shown) drawTo(upper.current, over, shown, ratio);
  }, [over, shown, ratio]);
  useLayoutEffect(() => {
    if (!canvas.current || !shown) return;
    const both: Draw = (g, s) => {
      draw(g, s);
      over?.(g, s);
    };
    drawn.set(canvas.current, { draw: both, size: shown, caption });
  }, [draw, over, shown, caption]);
  return (
    <div ref={box} className={`track ${className ?? ""}`}>
      <canvas ref={canvas} aria-hidden="true" />
      {over && <canvas ref={upper} aria-hidden="true" />}
    </div>
  );
}

/** These canvases, one below the other, as one picture. */
export function combined(canvases: Iterable<HTMLCanvasElement>, background: string, ink: string, font: string, ratio: number): HTMLCanvasElement {
  const parts = [...canvases].flatMap((c) => drawn.get(c) ?? []);
  const width = Math.max(...parts.map((p) => p.size.width));
  const height = parts.reduce((h, p) => h + p.size.height, 0);
  const out = document.createElement("canvas");
  out.width = Math.round(width * ratio);
  out.height = Math.round(height * ratio);
  const g = out.getContext("2d")!;
  g.fillStyle = background;
  g.fillRect(0, 0, out.width, out.height);
  let y = 0;
  for (const p of parts) {
    const c = document.createElement("canvas");
    drawTo(c, p.draw, p.size, ratio);
    g.drawImage(c, 0, Math.round(y * ratio));
    if (p.caption) {
      g.font = font;
      g.textBaseline = "middle";
      g.fillStyle = ink;
      g.fillText(p.caption, 4 * ratio, (y + p.size.height / 2) * ratio);
    }
    y += p.size.height;
  }
  return out;
}
