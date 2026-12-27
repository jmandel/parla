// Points on two axes: the vowel plane, and values along the session.
import { type PointerEvent, type ReactNode, memo, useMemo, useRef, useState } from "react";
import { useSize } from "../draw/canvas";
import { ticks } from "../view/timeline";

export type Shape = "dot" | "ring" | "triangle" | "square" | "diamond" | "cross";
export interface Spot {
  trial: number;
  x: number;
  y: number;
  shape: Shape;
  /** 0 is drawn strongest, 1 and 2 lighter. */
  tone: 0 | 1 | 2;
}
export interface Scaled {
  label: string;
  /** Grows to the left, or downwards. */
  reverse?: boolean;
  /** The least distance between the ends. */
  least: number;
  whole?: boolean;
}

const f1 = (v: number) => v.toFixed(1);
const round = (x: number, y: number, r: number) => `M${f1(x - r)} ${f1(y)}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
/** The outline of a mark around x, y. */
export const outline: Record<Shape, (x: number, y: number, r: number) => string> = {
  dot: round,
  ring: round,
  triangle: (x, y, r) => `M${f1(x)} ${f1(y - 1.3 * r)}L${f1(x + 1.2 * r)} ${f1(y + 0.9 * r)}H${f1(x - 1.2 * r)}Z`,
  square: (x, y, r) => `M${f1(x - r)} ${f1(y - r)}h${2 * r}v${2 * r}h${-2 * r}Z`,
  diamond: (x, y, r) => `M${f1(x)} ${f1(y - 1.4 * r)}l${1.4 * r} ${1.4 * r}l${-1.4 * r} ${1.4 * r}l${-1.4 * r} ${-1.4 * r}Z`,
  cross: (x, y, r) => `M${f1(x - r)} ${f1(y - r)}l${2 * r} ${2 * r}m0 ${-2 * r}l${-2 * r} ${2 * r}`,
};

export function range(values: number[], least: number): [number, number] {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  if (lo > hi) return [0, least];
  const pad = Math.max((hi - lo) * 0.06, (least - (hi - lo)) / 2);
  return [lo - pad, hi + pad];
}

const Marks = memo(function Marks({ spots, at, r }: { spots: Spot[]; at: (s: { x: number; y: number }) => [number, number]; r: number }) {
  // One path for each look: hundreds of points stay quick to draw.
  const groups = new Map<string, { shape: Shape; tone: number; d: string }>();
  for (const s of spots) {
    const key = `${s.shape} tone${s.tone}`;
    const g = groups.get(key) ?? { shape: s.shape, tone: s.tone, d: "" };
    const [x, y] = at(s);
    g.d += outline[s.shape](x, y, r);
    groups.set(key, g);
  }
  return [...groups.entries()].sort(([, a], [, b]) => b.tone - a.tone).map(([key, g]) => <path key={key} className={`mark ${key}`} d={g.d} />);
});

export function Scatter(props: {
  name: string;
  spots: Spot[];
  x: Scaled;
  y: Scaled;
  /** The trial on display, which may have newer values than `spots`. */
  current?: { x: number; y: number } | null;
  selected?: ReadonlySet<number>;
  onPick?: (trial: number) => void;
  /** Dragging draws a loop around trials. */
  onLasso?: (trials: number[]) => void;
  onHover?: (trial: number | null) => void;
  /** Drawn behind the marks; `area` is the plot in pixels. */
  behind?: (at: (s: { x: number; y: number }) => [number, number], area: { left: number; top: number; width: number; height: number }) => ReactNode;
  children?: (at: (s: { x: number; y: number }) => [number, number]) => ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const size = useSize(box);
  const { spots, current, selected } = props;
  const font = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.75;
  const { width = 0, height = 0 } = size ?? {};
  const left = font * 3.4;
  const bottom = font * 1.7;
  const [x0, x1] = useMemo(() => range([...spots.map((s) => s.x), ...(current ? [current.x] : [])], props.x.least), [spots, current?.x, props.x.least]);
  const [y0, y1] = useMemo(() => range([...spots.map((s) => s.y), ...(current ? [current.y] : [])], props.y.least), [spots, current?.y, props.y.least]);
  const [w, h] = [Math.max(1, width - left - 4), Math.max(1, height - bottom - 4)];
  const at = useMemo(() => {
    const [rx, ry] = [props.x.reverse, props.y.reverse];
    return (s: { x: number; y: number }): [number, number] => {
      const u = (s.x - x0) / (x1 - x0);
      const v = (s.y - y0) / (y1 - y0);
      return [left + (rx ? 1 - u : u) * w, 4 + (ry ? v : 1 - v) * h];
    };
  }, [x0, x1, y0, y1, w, h, left, props.x.reverse, props.y.reverse]);

  const nearest = (px: number, py: number): number | null => {
    let best: number | null = null;
    let distance = 14;
    for (const s of spots) {
      const [x, y] = at(s);
      const d = Math.hypot(x - px, y - py);
      if (d < distance) [best, distance] = [s.trial, d];
    }
    return best;
  };
  const [loop, setLoop] = useState<[number, number][] | null>(null);
  const point = (e: PointerEvent): [number, number] => {
    const b = box.current!.getBoundingClientRect();
    return [e.clientX - b.left, e.clientY - b.top];
  };
  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    if (props.onLasso) e.currentTarget.setPointerCapture(e.pointerId);
    setLoop([point(e)]);
  };
  const move = (e: PointerEvent) => {
    const p = point(e);
    if (loop && props.onLasso) setLoop([...loop, p]);
    else props.onHover?.(nearest(...p));
  };
  const up = (e: PointerEvent) => {
    if (!loop) return;
    setLoop(null);
    const far = loop.some(([x, y]) => Math.hypot(x - loop[0]![0], y - loop[0]![1]) > 6);
    if (far && props.onLasso) props.onLasso(spots.filter((s) => inside(at(s), loop)).map((s) => s.trial));
    else {
      const t = nearest(...point(e));
      if (t !== null) props.onPick?.(t);
    }
  };

  const tx = ticks(x0, x1, ((x1 - x0) * font * (props.x.whole ? 3 : 4)) / w);
  const ty = ticks(y0, y1, ((y1 - y0) * font * 2) / h);
  const now = current ? at(current) : null;
  const r = Math.max(2.2, Math.min(3.4, 60 / Math.sqrt(spots.length + 1)));
  return (
    <div
      ref={box}
      className={`scatter${props.onPick ? " active" : ""}`}
      role="img"
      aria-label={`${props.name}: ${spots.length} trials`}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => setLoop(null)}
      onPointerLeave={() => props.onHover?.(null)}
    >
      {size && width > 0 && (
        <svg width={width} height={height} fontSize={font * 0.92}>
          {props.behind?.(at, { left, top: 4, width: w, height: h })}
          <path className="frame" d={`M${left} 4V${4 + h}H${left + w}`} />
          {tx.values.map((v) => {
            const [x] = at({ x: v, y: y0 });
            return <text key={v} x={Math.min(x, left + w - font)} y={height - font * 0.35} textAnchor="middle">{v}</text>;
          })}
          {ty.values.map((v) => {
            const [, y] = at({ x: x0, y: v });
            return <text key={v} x={left - font * 0.4} y={y + font * 0.32} textAnchor="end">{v}</text>;
          })}
          <text className="axis" x={left + w} y={h - font * 0.2} textAnchor="end">{props.x.label}</text>
          <text className="axis" x={left + font * 0.4} y={4 + font * 0.9}>{props.y.label}</text>
          <Marks spots={spots} at={at} r={r} />
          {selected && selected.size > 0 && spots.filter((s) => selected.has(s.trial)).map((s) => {
            const [x, y] = at(s);
            return <circle key={s.trial} className="selected" cx={x} cy={y} r={r + 2.5} />;
          })}
          {props.children?.(at)}
          {now && (
            <g className="current">
              <path d={`M${now[0]} 4V${now[1] - r - 4}M${now[0]} ${now[1] + r + 4}V${4 + h}M${left} ${now[1]}H${now[0] - r - 4}M${now[0] + r + 4} ${now[1]}H${left + w}`} />
              <circle cx={now[0]} cy={now[1]} r={r + 3} />
            </g>
          )}
          {loop && loop.length > 1 && <polygon className="lasso" points={loop.map((p) => p.join()).join(" ")} />}
        </svg>
      )}
    </div>
  );
}

/** Whether the point lies in the loop, by counting the sides to its right. */
export function inside([x, y]: [number, number], loop: [number, number][]): boolean {
  let odd = false;
  for (let i = 0, j = loop.length - 1; i < loop.length; j = i++) {
    const [ax, ay] = loop[i]!;
    const [bx, by] = loop[j]!;
    if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) odd = !odd;
  }
  return odd;
}
