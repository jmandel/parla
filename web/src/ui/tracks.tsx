// Tracks that the Analyze and Edit modes share: overview, waveform, time axis, selection and playhead.
import { type KeyboardEvent, type PointerEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { scroll, selectAndShow, setView, zoom } from "../actions";
import * as player from "../audio/player";
import { type Draw, type Layout, Canvas, plotOf, useLayout, useSize } from "../draw/canvas";
import { drawPulses } from "../draw/corrections";
import { drawn } from "../draw/marks";
import { apart } from "../sound/correct";
import { useTheme } from "../draw/theme";
import { drawAxis, drawMarks, drawTimeAxis } from "../draw/tracks";
import { amplitude, drawWave, loadWave, waveTiles } from "../draw/wave";
import type { RecordingInfo } from "../engine/types";
import { fixed } from "../format";
import { store, useApp } from "../store";
import { type Plot, type View, followPlayhead, orderedRange, span, timeToX, wholeView, windowAt, xToTime } from "../view/timeline";

export function Overview({ info }: { info: RecordingInfo }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  waveTiles.useVersion();
  const loaded = amplitude(info);
  const box = useRef<HTMLDivElement>(null);
  const whole = useMemo(() => wholeView(info.duration), [info]);
  const plot: Plot = useMemo(() => ({ left: layout.left, width: plotOf(layout).width }), [layout]);
  const draw = useCallback<Draw>(
    (g, { height }) => {
      const each = height / info.channels;
      const scale = loaded || 1;
      for (let c = 0; c < info.channels; c++) drawWave(g, info, c, whole, plot, { top: c * each, height: each }, scale, theme.muted);
    },
    [info, whole, plot, theme, loaded],
  );
  const grab = useRef<number | null>(null);
  const place = (e: PointerEvent, first: boolean) => {
    const t = xToTime(whole, plot, e.clientX - box.current!.getBoundingClientRect().left);
    const v = store.get().view;
    if (first) grab.current = t >= v.from && t <= v.to ? t - v.from : span(v) / 2;
    setView(windowAt(info.duration, t - grab.current!, span(v)));
  };
  const left = timeToX(whole, plot, view.from);
  const width = Math.max(4, timeToX(whole, plot, view.to) - left);
  return (
    <div
      ref={box}
      className="overview"
      role="scrollbar"
      aria-label="Visible part"
      aria-orientation="horizontal"
      aria-controls="tracks"
      aria-valuemin={0}
      aria-valuemax={Number(info.duration.toFixed(3))}
      aria-valuenow={Number(view.from.toFixed(3))}
      aria-valuetext={`${fixed(view.from, 3)} to ${fixed(view.to, 3)} of ${fixed(info.duration, 3)} seconds`}
      tabIndex={0}
      onKeyDown={(e) => {
        const by = { ArrowLeft: -0.1, ArrowRight: 0.1, PageUp: -0.9, PageDown: 0.9, Home: -Infinity, End: Infinity }[e.key];
        if (by === undefined) return;
        e.preventDefault();
        scroll(Number.isFinite(by) ? by * span(view) : Math.sign(by) * info.duration);
      }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        place(e, true);
      }}
      onPointerMove={(e) => grab.current !== null && place(e, false)}
      onPointerUp={() => (grab.current = null)}
      onPointerCancel={() => (grab.current = null)}
    >
      <Canvas draw={draw} />
      <div className="visible" style={{ left, width }} />
    </div>
  );
}

/** Faint lines at these times, or nothing. */
export function useMarks(times: number[]): Draw | undefined {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const draw = useCallback<Draw>((g, { height }) => drawMarks(g, times, view, plotOf(layout), height, theme), [times, view, layout, theme]);
  return times.length ? draw : undefined;
}

/** `pulses`: with those of the voice analysis, while they are corrected. */
export function Wave({ info, marks, className, pulses = false }: { info: RecordingInfo; marks: number[]; className?: string; pulses?: boolean }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const tiles = waveTiles.useVersion();
  useEffect(() => loadWave(info, view, plotOf(layout).width * devicePixelRatio), [info, view, layout]);
  const draw = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      const each = size.height / info.channels;
      const max = amplitude(info);
      const scale = max || 1;
      for (let c = 0; c < info.channels; c++) {
        const middle = Math.round((c + 0.5) * each);
        g.fillStyle = theme.line;
        g.fillRect(plot.left, middle, plot.width, 1);
        drawWave(g, info, c, view, plot, { top: c * each, height: each }, scale, theme.wave);
        if (c > 0) {
          g.fillStyle = theme.line;
          g.fillRect(plot.left, Math.round(c * each), plot.width, 1);
        }
        if (max && layout.left) {
          g.save();
          g.translate(0, c * each);
          const labels = { side: "left" as const, scale: { lo: -scale / 0.95, hi: scale / 0.95 }, unit: "", colour: theme.muted };
          drawAxis(g, labels, layout, { width: size.width, height: each }, theme);
          g.restore();
        }
      }
      if (max !== null) drawn("waveform", info.id);
    },
    [info, view, layout, theme, tiles],
  );
  const lines = useMarks(marks);
  const found = useApp((s) => (pulses && s.correcting === "pulses" ? s.pulses.value : null));
  const over = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      const together = found && found.times.length > 1 ? (found.times.at(-1)! - found.times[0]!) / (found.times.length - 1) : Infinity;
      if (found && (together === Infinity || apart(together, view, plot))) drawPulses(g, found, view, plot, size.height, theme);
      lines?.(g, size);
    },
    [found, lines, view, layout, theme],
  );
  return <Canvas draw={draw} over={found ? over : lines} className={className} />;
}

export function TimeAxis() {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const draw = useCallback<Draw>((g, size) => drawTimeAxis(g, view, layout, size, theme), [view, layout, theme]);
  return <Canvas draw={draw} className="time-axis" />;
}

/** The selection or cursor, over all tracks. */
export function Selection() {
  const plot = plotOf(useLayout());
  const view = useApp((s) => s.view);
  const r = useApp((s) => s.selection);
  if (!r || r.to < view.from || r.from > view.to) return null;
  const left = timeToX(view, plot, r.from) - plot.left;
  const width = timeToX(view, plot, r.to) - plot.left - left;
  return (
    <div className="overlay" style={{ left: plot.left, width: plot.width }}>
      {width === 0 ? (
        <div className="cursor" style={{ transform: `translateX(${left}px)` }} />
      ) : (
        <div className="selection" style={{ left, width }} />
      )}
    </div>
  );
}

/** Moves with the sound without re-rendering anything else. `toView` maps the time in the sound to the axis. */
export function Playhead({ toView = (t) => t }: { toView?: (t: number) => number }) {
  const plot = plotOf(useLayout());
  const playing = useApp((s) => s.playing);
  const line = useRef<HTMLDivElement>(null);
  const latest = useRef({ plot, toView });
  latest.current = { plot, toView };
  useEffect(() => {
    if (!playing) return;
    let frame = 0;
    const tick = () => {
      frame = requestAnimationFrame(tick);
      const at = player.position();
      if (!line.current) return;
      line.current.hidden = at === null;
      if (at === null) return;
      const t = latest.current.toView(playing.from + at);
      const { view } = store.get();
      const followed: View = followPlayhead(view, t);
      if (followed !== view) setView(followed);
      line.current.style.transform = `translateX(${timeToX(followed, latest.current.plot, t) - latest.current.plot.left}px)`;
    };
    tick();
    return () => cancelAnimationFrame(frame);
  }, [playing]);
  if (!playing) return null;
  return (
    <div className="overlay" style={{ left: plot.left, width: plot.width }}>
      <div ref={line} className="playhead" hidden />
    </div>
  );
}

/** Gives the tracks inside a shared layout that follows the width and the reader's text size. */
export function useTrackLayout(ref: { current: Element | null }, make: (width: number) => Layout): Layout | null {
  const size = useSize(ref);
  const [root, setRoot] = useState(0);
  useLayoutEffect(() => {
    // The text size can change without a change in width.
    const probe = document.createElement("div");
    probe.style.cssText = "position:absolute;width:1rem;visibility:hidden";
    document.body.append(probe);
    const o = new ResizeObserver(() => setRoot(probe.getBoundingClientRect().width));
    o.observe(probe);
    return () => {
      o.disconnect();
      probe.remove();
    };
  }, []);
  const width = size?.width;
  return useMemo(() => (width ? make(width) : null), [width, root, make]);
}

/** The ends of a selection made with Shift and the arrow keys: `active` is the one that moves. */
let keyed: { selection: unknown; anchor: number; active: number } | null = null;

/** Keys that move the cursor, extend the selection, zoom and scroll. Returns whether the key was used. */
export function timeKeys(e: KeyboardEvent): boolean {
  if (e.ctrlKey || e.metaKey || e.altKey) return false;
  const { view, selection } = store.get();
  const step = span(view) / 100;
  const s = selection ?? { from: view.from, to: view.from };
  const { anchor, active } = keyed && keyed.selection === selection ? keyed : { anchor: s.from, active: s.to };
  const move = (to: number) => {
    const t = Math.min(Math.max(to, 0), view.duration);
    const from = e.shiftKey ? anchor : t;
    selectAndShow(orderedRange(from, t), t);
    keyed = { selection: store.get().selection, anchor: from, active: t };
  };
  switch (e.key) {
    case "ArrowLeft":
      move(e.shiftKey || s.from === s.to ? active - step : s.from);
      return true;
    case "ArrowRight":
      move(e.shiftKey || s.from === s.to ? active + step : s.to);
      return true;
    case "Home":
      move(0);
      return true;
    case "End":
      move(view.duration);
      return true;
    case "PageUp":
      scroll(-0.9 * span(view));
      return true;
    case "PageDown":
      scroll(0.9 * span(view));
      return true;
    case "+":
    case "=":
      zoom(1.5);
      return true;
    case "-":
      zoom(1 / 1.5);
      return true;
  }
  return false;
}
