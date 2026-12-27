// Pitch and duration editing: points over the original contour, resynthesised by overlap-add.
import { useCallback, useMemo, useRef, useState } from "react";
import { dismiss, edit, finishGesture, pitchPointsNow, report } from "../actions";
import {
  DURATION_LIMITS, PITCH_LIMITS, addPoint, movePoint, multiply, scaleRange, semitones, setRange, toOriginalTime, valueAt, within,
} from "../doc/points";
import { type Draw, type Layout, Canvas, LayoutContext, layoutFor, plotOf, useLayout } from "../draw/canvas";
import { useTheme } from "../draw/theme";
import { type Scale, drawAxis, drawPoints, drawTitle, scaleAround, yOf } from "../draw/tracks";
import { engine } from "../engine-instance";
import type { PitchData, RecordingInfo, TierPoint } from "../engine/types";
import { fixed } from "../format";
import { type PointFocus, store, useApp, useDoc } from "../store";
import { type Range, type View, timeToX } from "../view/timeline";
import { Button, Field, NumberInput } from "./controls";
import { TimeRange } from "./Measurements";
import { type Drag, type Point, reach, selectionDrag, useTimeGestures } from "./pointer";
import { Overview, Playhead, Selection, TimeAxis, Wave, timeKeys, useTrackLayout } from "./tracks";

type Kind = PointFocus["kind"];
const LIMITS = { pitch: PITCH_LIMITS, duration: DURATION_LIMITS };
const DURATION_SCALE: Scale = { lo: 0, hi: 3 };

const range = (s: Range | null): Range | null => (s && s.to > s.from ? s : null);

const setPoints = (kind: Kind, points: TierPoint[], gesture: string | null = null) =>
  edit((d) => (kind === "pitch" ? { ...d, pitchPoints: points } : { ...d, durationPoints: points }), gesture);

const pointsOf = (kind: Kind): TierPoint[] | null => {
  const s = store.get();
  const d = s.history!.present;
  return kind === "duration" ? d.durationPoints : (d.pitchPoints ?? s.points.value);
};

function nearestPoint(points: TierPoint[], p: { x: number; y: number }, view: View, layout: Layout, scale: Scale, height: number, r: number): number {
  let best = -1;
  let distance = r;
  points.forEach((q, i) => {
    const d = Math.hypot(timeToX(view, plotOf(layout), q.time) - p.x, yOf(scale, height, q.value) - p.y);
    if (d <= distance) [best, distance] = [i, d];
  });
  return best;
}

const setActive = (point: PointFocus | null) => store.set({ point });

function add(kind: Kind, time: number, value: number): void {
  const next = addPoint(pointsOf(kind) ?? [], time, value, LIMITS[kind]);
  setPoints(kind, next);
  setActive({ kind, index: next.findIndex((p) => p.time === time) });
}

/** A point at the cursor that leaves the contour as it is, ready to be dragged. */
function addAtCursor(kind: Kind): void {
  const { selection } = store.get();
  if (selection) add(kind, selection.from, valueAt(pointsOf(kind) ?? [], selection.from, kind === "pitch" ? 100 : 1));
}

/** Which points Remove takes: the one clicked last, or those in the selection. */
function removable(kind: Kind, points: TierPoint[] | null, active: PointFocus | null, selection: Range | null): TierPoint[] {
  if (!points) return [];
  if (active?.kind === kind && points[active.index]) return [points[active.index]!];
  const r = range(selection);
  return r ? points.filter((p) => within(p, r)) : [];
}

function remove(kind: Kind): void {
  const { point, selection } = store.get();
  const points = pointsOf(kind);
  const gone = removable(kind, points, point, selection);
  if (!gone.length) return;
  setPoints(kind, points!.filter((p) => !gone.includes(p)));
  setActive(null);
}

/** Up and down keys: by a semitone, or by 5%. */
function nudge(steps: number): void {
  const { point, selection } = store.get();
  const kind = point?.kind ?? "pitch";
  const list = pointsOf(kind);
  if (!list) return;
  const factor = kind === "pitch" ? semitones(steps) : 1.05 ** steps;
  const only = point && list[point.index];
  const { min, max } = LIMITS[kind];
  setPoints(
    kind,
    only
      ? list.map((p) => (p === only ? { ...p, value: Math.min(Math.max(p.value * factor, min), max) } : p))
      : multiply(list, range(selection), factor, LIMITS[kind]),
  );
}

/** Dragging a point; if it lies in the selection, all selected points go up or down with it. */
function pointDrag(start: Point, y: (p: Point) => number, kind: Kind, index: number, scale: Scale, height: number): Drag {
  const points = pointsOf(kind)!;
  const s = store.get();
  const selected = range(s.selection);
  const point = points[index]!;
  const group = selected && within(point, selected);
  const gesture = `point ${performance.now()}`;
  const offset = yOf(scale, height, point.value) - y(start);
  const shift = start.time - point.time;
  return {
    move: (p) => {
      const value = Math.max(1e-3, scale.hi - ((y(p) + offset) / height) * (scale.hi - scale.lo));
      setPoints(
        kind,
        group
          ? multiply(points, selected, value / point.value, LIMITS[kind])
          : movePoint(points, index, p.time - shift, value, LIMITS[kind], s.recording!.info.duration),
        gesture,
      );
    },
    end: () => finishGesture(),
    cancel: () => {
      setPoints(kind, points, gesture);
      finishGesture();
    },
  };
}

function PitchTrack({ original, points, scale, active }: { original: PitchData | null; points: TierPoint[] | null; scale: Scale; active: PointFocus | null }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const selected = range(useApp((s) => s.selection));
  const draw = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      if (original) {
        // The contour of the Analyze mode stays visible behind the points: it shows what an edit changed,
        // and pitch that the floor or ceiling for editing left out.
        const { axis, hz } = original;
        g.save();
        g.beginPath();
        g.rect(plot.left, 0, plot.width, size.height);
        g.clip();
        g.fillStyle = theme.muted;
        g.globalAlpha = 0.45;
        const w = Math.max(3, (plot.width * axis.dx) / (view.to - view.from));
        hz.forEach((v, i) => {
          if (Number.isNaN(v)) return;
          g.fillRect(timeToX(view, plot, axis.x1 + i * axis.dx) - w / 2, yOf(scale, size.height, v) - 3, w, 6);
        });
        g.restore();
      }
      if (points) {
        const chosen = (p: TierPoint, i: number) => (active?.kind === "pitch" && active.index === i) || (!!selected && within(p, selected));
        drawPoints(g, points, null, scale, chosen, view, plot, size.height, theme.pitch, theme);
      }
      drawAxis(g, { side: "left", scale, unit: "Hz", colour: theme.pitch }, layout, size, theme);
      const grey = (x: number, y: number) => {
        g.globalAlpha = 0.45;
        g.fillStyle = theme.muted;
        g.fillRect(x - 5, y - 3, 10, 6);
        g.globalAlpha = 1;
      };
      drawTitle(g, "Pitch", layout, theme, original ? { text: "original", mark: grey } : undefined);
    },
    [original, points, scale, view, layout, theme, selected, active],
  );
  return <Canvas draw={draw} className="pitch-track" />;
}

function DurationTrack({ points, active }: { points: TierPoint[]; active: PointFocus | null }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const selected = range(useApp((s) => s.selection));
  const draw = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      g.fillStyle = theme.line;
      g.fillRect(plot.left, 0, plot.width, 1);
      g.fillRect(plot.left, Math.round(yOf(DURATION_SCALE, size.height, 1)), plot.width, 1);
      const chosen = (p: TierPoint, i: number) => (active?.kind === "duration" && active.index === i) || (!!selected && within(p, selected));
      drawPoints(g, points, 1, DURATION_SCALE, chosen, view, plot, size.height, theme.formant, theme);
      drawAxis(g, { side: "left", scale: DURATION_SCALE, unit: "×", colour: theme.formant, at: [1, 2] }, layout, size, theme);
      drawTitle(g, "Relative duration", layout, theme);
    },
    [points, view, layout, theme, selected, active],
  );
  return <Canvas draw={draw} className="duration-track" />;
}

export function Edit({ info }: { info: RecordingInfo }) {
  const stage = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState<HTMLDivElement | null>(null);
  const layout = useTrackLayout(stage, layoutFor);
  const doc = useDoc();
  const pitch = useApp((s) => s.pitch);
  const derived = useApp((s) => s.points);
  const playing = useApp((s) => s.playing);
  const selection = useApp((s) => s.selection);
  const active = useApp((s) => s.point);
  const points = doc.pitchPoints ?? derived.value;
  // The scale stands still during a drag, and then makes room for what was changed.
  const resting = useApp((s) => s.history!.gesture === null);
  const last = useRef<Scale>({ lo: 50, hi: 300 });
  const scale = useMemo(() => {
    if (!resting) return last.current;
    const values = [...(pitch.value ? pitch.value.hz : []), ...(points ?? []).map((p) => p.value)].filter((v) => !Number.isNaN(v));
    const s = scaleAround(values, 40);
    // Room above and below to drag into.
    if (s) last.current = { lo: Math.max(0, s.lo - (s.hi - s.lo) * 0.3), hi: s.hi + (s.hi - s.lo) * 0.3 };
    return last.current;
  }, [pitch.value, points, resting]);

  const track = (p: Point): { kind: Kind; box: DOMRect; y: number } | null => {
    const top = area!.getBoundingClientRect().top;
    for (const kind of ["pitch", "duration"] as const) {
      const box = area!.querySelector(`.${kind}-track`)!.getBoundingClientRect();
      const y = p.y + top - box.top;
      if (y >= 0 && y < box.height) return { kind, box, y };
    }
    return null;
  };
  const scaleOf = (kind: Kind) => (kind === "pitch" ? scale : DURATION_SCALE);

  useTimeGestures(area, layout, (p) => {
    dismiss();
    const t = track(p);
    const list = t && pointsOf(t.kind);
    if (t && list) {
      const i = nearestPoint(list, { x: p.x, y: t.y }, store.get().view, layout!, scaleOf(t.kind), t.box.height, reach(p.touch) + 5);
      if (i >= 0) {
        setActive({ kind: t.kind, index: i });
        const top = t.box.top - area!.getBoundingClientRect().top;
        return pointDrag(p, (q) => q.y - top, t.kind, i, scaleOf(t.kind), t.box.height);
      }
    }
    setActive(null);
    return selectionDrag(p, layout!, []);
  });

  const error = pitch.error ?? derived.error;
  return (
    <div className="stage editing" ref={stage}>
      {layout && (
        <LayoutContext value={layout}>
          <Overview info={info} />
          <div
            id="tracks"
            className="tracks"
            ref={setArea}
            tabIndex={0}
            role="application"
            aria-roledescription="signal"
            aria-label="Waveform, pitch points over the original pitch in grey, and duration points"
            aria-describedby="position"
            onDoubleClick={(e) => {
              const box = area!.getBoundingClientRect();
              const p = { x: e.clientX - box.left, y: e.clientY - box.top } as Point;
              const t = track(p);
              if (!t) return;
              const s = scaleOf(t.kind);
              const v = store.get().view;
              const time = v.from + ((p.x - layout.left) / plotOf(layout).width) * (v.to - v.from);
              if (time < v.from || time > v.to) return;
              if (nearestPoint(pointsOf(t.kind) ?? [], { x: p.x, y: t.y }, v, layout, s, t.box.height, 6) >= 0) return;
              add(t.kind, time, s.hi - (t.y / t.box.height) * (s.hi - s.lo));
            }}
            onKeyDown={(e) => {
              if (e.key === "Delete" || e.key === "Backspace") remove(active?.kind ?? "pitch");
              else if (e.key === "Enter") addAtCursor(active?.kind ?? "pitch");
              else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                e.preventDefault();
                nudge(e.key === "ArrowUp" ? 1 : -1);
              } else if (timeKeys(e)) {
                e.preventDefault();
                setActive(null);
              }
            }}
          >
            <Wave info={info} marks={NONE} className="wave" />
            <div className="edit-track">
              <PitchTrack original={pitch.value} points={points} scale={scale} active={active} />
              {error && <div className="track-error" role="alert"><p>{error}</p></div>}
            </div>
            <DurationTrack points={doc.durationPoints} active={active} />
            <Selection />
            <Playhead toView={playing?.what === "result" ? (t) => toOriginalTime(doc.durationPoints, t, info.duration) : undefined} />
          </div>
          <TimeAxis />
          <div id="position" className="hidden" aria-live="polite">
            {selection ? `${fixed(selection.from, 3)} to ${fixed(selection.to, 3)} s` : "Nothing selected"}
          </div>
        </LayoutContext>
      )}
    </div>
  );
}

const NONE: number[] = [];

/** A value and the button that applies it. */
function Operation({ unit, initial, min, max, action, apply }: {
  unit: string;
  initial: number;
  min?: number;
  max?: number;
  action: string;
  apply: (v: number) => void;
}) {
  const [value, setValue] = useState(initial);
  return (
    <div className="operation">
      <NumberInput label={`${action}, ${unit === "st" ? "semitones" : "factor"}`} value={value} min={min} max={max} onChange={(v) => setValue(v!)} />
      <span className="unit">{unit}</span>
      <Button label={action} onClick={() => apply(value)} />
    </div>
  );
}

function PointButtons({ kind, points }: { kind: Kind; points: TierPoint[] | null }) {
  const selection = useApp((s) => s.selection);
  const active = useApp((s) => s.point);
  const gone = removable(kind, points, active, selection).length;
  const { pitchPoints, durationPoints } = useDoc();
  const edited = kind === "pitch" ? pitchPoints !== null : durationPoints.length > 0;
  return (
    <div className="point-buttons">
      <Button label="Add point" name={`Add ${kind} point`} disabled={!selection || range(selection) !== null} onClick={() => addAtCursor(kind)} />
      <Button label={gone > 1 ? "Remove points" : "Remove point"} name={`Remove ${kind} point${gone > 1 ? "s" : ""}`} disabled={!gone} onClick={() => remove(kind)} />
      <Button label={`Reset ${kind}`} disabled={!edited} onClick={() => edit((d) => (kind === "pitch" ? { ...d, pitchPoints: null } : { ...d, durationPoints: [] }))} />
    </div>
  );
}

export function EditPanel() {
  const doc = useDoc();
  const derived = useApp((s) => s.points.value);
  const r = range(useApp((s) => s.selection));
  const change = (f: (p: TierPoint[]) => TierPoint[] | Promise<TierPoint[]>) =>
    void pitchPointsNow().then(f).then((p) => setPoints("pitch", p)).catch(report);
  return (
    <div className="measurements">
      <TimeRange />
      <section>
        <div className="heading"><h3>{r ? "Pitch of the selection" : "Pitch"}</h3></div>
        <Operation unit="st" initial={2} action="Shift pitch" apply={(v) => change((p) => multiply(p, r, semitones(v), PITCH_LIMITS))} />
        <Operation unit="×" initial={1.5} min={0} max={10} action="Scale range" apply={(v) => change((p) => scaleRange(p, r, v, PITCH_LIMITS))} />
        <Operation unit="st" initial={2} min={0} action="Simplify" apply={(v) => change(async (p) => {
          const simple = await engine.simplifyPoints(p.filter((q) => within(q, r)), v);
          return [...p.filter((q) => !within(q, r)), ...simple].sort((a, b) => a.time - b.time);
        })} />
        <PointButtons kind="pitch" points={doc.pitchPoints ?? derived} />
      </section>
      <section>
        <div className="heading"><h3>{r ? "Duration of the selection" : "Duration"}</h3></div>
        <Operation unit="×" initial={1.5} min={DURATION_LIMITS.min} max={DURATION_LIMITS.max} action="Set duration"
          apply={(v) => edit((d) => ({ ...d, durationPoints: setRange(d.durationPoints, r, v) }))} />
        <PointButtons kind="duration" points={doc.durationPoints} />
      </section>
      <section>
        <div className="heading"><h3>Pitch analysis</h3></div>
        {(["floor", "ceiling"] as const).map((key) => (
          <Field key={key} label={`Pitch ${key}`} unit="Hz">
            {(id) => (
              <NumberInput id={id} value={doc.manipulation[key]} positive onDone={finishGesture}
                onChange={(v) => edit((d) => ({ ...d, manipulation: { ...d.manipulation, [key]: v! } }), `manipulation.${key}`)} />
            )}
          </Field>
        ))}
      </section>
    </div>
  );
}
