// Selecting, zooming and scrolling with mouse, pen or touch. Every track area uses this.
import { useEffect, useRef } from "react";
import { select, selectAndShow, setView } from "../actions";
import { type Layout, plotOf } from "../draw/canvas";
import { store } from "../store";
import { type View, edgeAt, orderedRange, secondsPerPixel, snap, span, windowAt, xToTime, zoomAt, scrollBy } from "../view/timeline";

export interface Point {
  /** Pixels from the left and top of the area. */
  x: number;
  y: number;
  time: number;
  shift: boolean;
  touch: boolean;
}

export interface Drag {
  move: (p: Point) => void;
  /** `moved` is false for a click. */
  end: (moved: boolean, p: Point) => void;
  /** A second finger came down. */
  cancel?: () => void;
}

export const SNAP = 5;
export const reach = (touch: boolean) => (touch ? 16 : 5);

/** The usual gesture: drag selects, dragging an edge adjusts, Shift extends, a click places the cursor. */
export function selectionDrag(start: Point, layout: Layout, candidates: number[]): Drag {
  const { view, selection } = store.get();
  const plot = plotOf(layout);
  const tolerance = SNAP * secondsPerPixel(view, plot);
  const edge = selection && edgeAt(view, plot, selection, start.x, reach(start.touch));
  const anchor =
    selection && edge
      ? edge === "from" ? selection.to : selection.from
      : selection && start.shift
        ? Math.abs(start.time - selection.from) > Math.abs(start.time - selection.to) ? selection.from : selection.to
        : snap(start.time, candidates, tolerance);
  const to = (p: Point) => {
    const v = store.get().view;
    const t = snap(p.time, candidates, SNAP * secondsPerPixel(v, plot));
    selectAndShow(orderedRange(anchor, t), t);
  };
  if (!edge) to(start);
  return {
    move: to,
    end: (moved, p) => {
      if (moved) to(p);
    },
    cancel: () => select(selection),
  };
}

export function useTimeGestures(el: HTMLElement | null, layout: Layout | null, begin: (p: Point) => Drag | null) {
  const latest = useRef({ layout, begin });
  latest.current = { layout, begin };

  useEffect(() => {
    if (!el) return;
    const fingers = new Map<number, number>();
    let drag: { handler: Drag; id: number; x: number; y: number; moved: boolean } | null = null;
    let pinch: { view: View; xs: [number, number] } | null = null;

    const point = (e: PointerEvent | WheelEvent, touch = false): Point => {
      const box = el.getBoundingClientRect();
      const x = e.clientX - box.left;
      return { x, y: e.clientY - box.top, time: xToTime(store.get().view, plotOf(latest.current.layout!), x), shift: e.shiftKey, touch };
    };

    const down = (e: PointerEvent) => {
      if (e.button !== 0 || (e.target as Element).closest("button, input")) return;
      el.setPointerCapture(e.pointerId);
      const p = point(e, e.pointerType === "touch");
      if (e.pointerType === "touch") fingers.set(e.pointerId, p.x);
      if (fingers.size === 2) {
        drag?.handler.cancel?.();
        drag = null;
        pinch = { view: store.get().view, xs: [...fingers.values()] as [number, number] };
      } else if (!drag && !pinch) {
        const handler = latest.current.begin(p);
        if (handler) drag = { handler, id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
      }
    };

    const move = (e: PointerEvent) => {
      const p = point(e, e.pointerType === "touch");
      if (fingers.has(e.pointerId)) fingers.set(e.pointerId, p.x);
      if (pinch && fingers.size === 2) {
        const plot = plotOf(latest.current.layout!);
        const [a, b] = [...fingers.values()] as [number, number];
        const { view, xs } = pinch;
        const before = Math.max(20, Math.abs(xs[1] - xs[0]));
        const now = Math.max(20, Math.abs(b - a));
        const held = view.from + (((xs[0] + xs[1]) / 2 - plot.left) / plot.width) * span(view);
        const length = (span(view) * before) / now;
        const z = zoomAt(view, now / before, held);
        setView(windowAt(view.duration, held - (((a + b) / 2 - plot.left) / plot.width) * Math.min(length, view.duration), span(z)));
      } else if (drag?.id === e.pointerId) {
        if (!drag.moved && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < (e.pointerType === "touch" ? 6 : 3)) return;
        drag.moved = true;
        drag.handler.move(p);
      }
    };

    const up = (e: PointerEvent) => {
      fingers.delete(e.pointerId);
      if (fingers.size === 0) pinch = null;
      if (drag?.id !== e.pointerId) return;
      const { handler, moved } = drag;
      drag = null;
      if (e.type === "pointercancel") handler.cancel?.();
      else handler.end(moved, point(e, e.pointerType === "touch"));
    };

    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const lines = e.deltaMode === 1 ? 20 : e.deltaMode === 2 ? 300 : 1;
      const { view } = store.get();
      if (e.ctrlKey || e.metaKey) {
        const amount = Math.min(Math.max(e.deltaY * lines, -120), 120);
        setView(zoomAt(view, Math.exp(-amount * (Math.abs(e.deltaY) < 20 && lines === 1 ? 0.012 : 0.004)), point(e).time));
      } else {
        const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
        setView(scrollBy(view, d * lines * secondsPerPixel(view, plotOf(latest.current.layout!))));
      }
    };

    el.addEventListener("pointerdown", down);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeEventListener("wheel", wheel);
    };
  }, [el]);
}
