// Editing: points for pitch and duration, resynthesised by overlap-add, or for formants, moved by filtering.
import { useCallback, useMemo, useRef, useState } from "react";
import { dismiss, edit, finishGesture, focusItem, pitchPointsNow, report } from "../actions";
import { DURATION_LIMITS, PITCH_LIMITS, multiply, scaleRange, semitones, setRange, toOriginalTime, valueAt, within } from "../doc/points";
import { itemAt } from "../doc/tiers";
import { type Draw, Canvas, LayoutContext, layoutFor, plotOf, useLayout } from "../draw/canvas";
import { useTheme } from "../draw/theme";
import { type Scale, drawAxis, drawPoints, drawTier, drawTitle, joined, scaleAround, yOf } from "../draw/tracks";
import { engine } from "../engine-instance";
import type { AnnotationTier, PitchData, RecordingInfo, TierPoint } from "../engine/types";
import { fixed } from "../format";
import { type PointFocus, type PointKind, store, useApp, useDoc } from "../store";
import { timeToX } from "../view/timeline";
import { applyEdits } from "../sound/change";
import { removeSelection } from "../sound/edit";
import { Spectrogram } from "./Analyze";
import { SoundPanel } from "./EditSound";
import { FormantPanel, FormantTrack, formantKey, formantTop } from "./EditFormants";
import { Button, Field, NumberInput, Operation } from "./controls";
import { TimeRange } from "./Measurements";
import { type Point, reach, selectionDrag, useTimeGestures } from "./pointer";
import { add, addAtCursor, formantKinds, nearestPoint, nudge, pointDrag, pointsOf, range, removable, remove, setActive, setPoints } from "./points";
import { Overview, Playhead, Selection, TimeAxis, Wave, timeKeys, useTrackLayout } from "./tracks";

const DURATION_SCALE: Scale = { lo: 0, hi: 3 };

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

/** The labels, to select by; they are changed in Analyze. */
function LabelRow({ tier, index }: { tier: AnnotationTier; index: number }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const focus = useApp((s) => s.focus);
  const mine = focus?.tier === index ? focus : null;
  const draw = useCallback<Draw>((g, size) => drawTier(g, tier, mine, view, layout, size, theme), [tier, mine, view, layout, theme]);
  return (
    <div className={`tier${layout.left ? "" : " stacked"}`} data-tier={index}>
      <div className="tier-head" style={layout.left ? { width: layout.left } : undefined}>
        <div className="tier-name"><span className="text">{tier.name}</span></div>
      </div>
      <Canvas draw={draw} className={`tier-body ${tier.type}`} caption={tier.name} />
    </div>
  );
}

interface Track {
  kinds: PointKind[];
  scale: Scale;
  box: DOMRect;
  /** Of the pointer, from the top of the track. */
  y: number;
}

export function Edit({ info }: { info: RecordingInfo }) {
  const stage = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState<HTMLDivElement | null>(null);
  const layout = useTrackLayout(stage, layoutFor);
  const doc = useDoc();
  const editing = useApp((s) => s.editing);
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

  const trackAt = (p: Point): Track | null => {
    const top = area!.getBoundingClientRect().top;
    const tracks: [string, PointKind[], Scale][] =
      editing === "sound"
        ? []
        : editing === "formants"
        ? [["formant", formantKinds(), { lo: 0, hi: formantTop(doc, info) }]]
        : [["pitch", ["pitch"], scale], ["duration", ["duration"], DURATION_SCALE]];
    for (const [name, kinds, scale] of tracks) {
      const box = area!.querySelector(`.${name}-track`)!.getBoundingClientRect();
      const y = p.y + top - box.top;
      if (y >= 0 && y < box.height) return { kinds, scale, box, y };
    }
    return null;
  };
  const pointAt = ({ kinds, scale, box, y }: Track, x: number, reach: number): PointFocus | null => {
    let best: (PointFocus & { distance: number }) | null = null;
    for (const kind of kinds) {
      const points = pointsOf(kind) ?? [];
      // Zoomed out, there would be a point under the pointer everywhere, and nothing could be selected.
      if (typeof kind === "number" && !joined(points, store.get().view, plotOf(layout!))) continue;
      const near = nearestPoint(points, { x, y }, store.get().view, layout!, scale, box.height, reach);
      if (near && near.distance < (best?.distance ?? Infinity)) best = { kind, ...near };
    }
    return best && { kind: best.kind, index: best.index };
  };

  useTimeGestures(area, layout, (p) => {
    dismiss();
    setActive(null);
    const top = area!.getBoundingClientRect().top;
    const row = [...area!.querySelectorAll<HTMLElement>("[data-tier]")].find((el) => {
      const r = el.getBoundingClientRect();
      return p.y + top >= r.top && p.y + top < r.bottom;
    });
    if (row) {
      const index = Number(row.dataset.tier);
      const item = itemAt(doc.tiers[index]!, p.time);
      if (item >= 0) focusItem(index, item);
      return null;
    }
    const t = trackAt(p);
    const point = t && pointAt(t, p.x, reach(p.touch) + 5);
    if (!point) return selectionDrag(p, layout!, []);
    setActive(point);
    const from = t.box.top - top;
    return pointDrag(p, (q) => q.y - from, point.kind, point.index, t.scale, t.box.height);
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
            aria-label={editing === "sound" ? "Waveform, spectrogram and labels" : editing === "formants" ? "Waveform, and formant points over the spectrogram" : "Waveform, pitch points over the original pitch in grey, and duration points"}
            aria-describedby="position"
            onDoubleClick={(e) => {
              const box = area!.getBoundingClientRect();
              const p = { x: e.clientX - box.left, y: e.clientY - box.top } as Point;
              const t = trackAt(p);
              if (!t) return;
              const v = store.get().view;
              const time = v.from + ((p.x - layout.left) / plotOf(layout).width) * (v.to - v.from);
              if (time < v.from || time > v.to || pointAt(t, p.x, 6)) return;
              const value = t.scale.hi - (t.y / t.box.height) * (t.scale.hi - t.scale.lo);
              // Of several formants, the one that passes nearest gets the point.
              const away = (kind: PointKind) => Math.abs(valueAt(pointsOf(kind) ?? [], time, value) - value);
              const kind = t.kinds.reduce<PointKind | null>((a, b) => (a === null || away(b) < away(a) ? b : a), null);
              if (kind !== null) add(kind, time, value);
            }}
            onKeyDown={(e) => {
              if (editing === "sound") {
                if (e.key === "Delete" || e.key === "Backspace") removeSelection();
                else if (!timeKeys(e)) return;
                return e.preventDefault();
              }
              if (editing === "formants" && formantKey(e)) return e.preventDefault();
              if (e.key === "Delete" || e.key === "Backspace") remove([active?.kind ?? "pitch"]);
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
            {editing === "sound" ? <Spectrogram info={info} times={NONE} /> : editing === "formants" ? <FormantTrack info={info} /> : (
              <>
                <div className="edit-track">
                  <PitchTrack original={pitch.value} points={points} scale={scale} active={active} />
                  {error && <div className="track-error" role="alert"><p>{error}</p></div>}
                </div>
                <DurationTrack points={doc.durationPoints} active={active} />
              </>
            )}
            {doc.tiers.length > 0 && <div className="tiers">{doc.tiers.map((t, i) => <LabelRow key={i} tier={t} index={i} />)}</div>}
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

/** The result becomes the sound of the document, to be analysed and edited on. */
function ApplyEdits() {
  return (
    <div className="moves"><Button label="Apply to the sound" onClick={() => void applyEdits().catch(report)} /></div>
  );
}

function PointButtons({ kind, points }: { kind: "pitch" | "duration"; points: TierPoint[] | null }) {
  const selection = useApp((s) => s.selection);
  const active = useApp((s) => s.point);
  const gone = removable(kind, points, active, selection).length;
  const { pitchPoints, durationPoints } = useDoc();
  const edited = kind === "pitch" ? pitchPoints !== null : durationPoints.length > 0;
  return (
    <div className="point-buttons">
      <Button label="Add point" name={`Add ${kind} point`} disabled={!selection || range(selection) !== null} onClick={() => addAtCursor(kind)} />
      <Button label={gone > 1 ? "Remove points" : "Remove point"} name={`Remove ${kind} point${gone > 1 ? "s" : ""}`} disabled={!gone} onClick={() => remove([kind])} />
      <Button label={`Reset ${kind}`} disabled={!edited} onClick={() => edit((d) => (kind === "pitch" ? { ...d, pitchPoints: null } : { ...d, durationPoints: [] }))} />
    </div>
  );
}

export function EditPanel() {
  const editing = useApp((s) => s.editing);
  return editing === "formants" ? <FormantPanel /> : editing === "sound" ? <SoundPanel /> : <PitchPanel />;
}

function PitchPanel() {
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
      {(doc.pitchPoints || doc.durationPoints.length > 0) && <ApplyEdits />}
      <section>
        <div className="heading"><h3>Pitch analysis</h3></div>
        {doc.pitchEdits && <p className="hint">The points follow the pitch as corrected in Analyze.</p>}
        {!doc.pitchEdits && (["floor", "ceiling"] as const).map((key) => (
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
