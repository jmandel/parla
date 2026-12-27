// The formants of the Edit mode: F1 to F5 as lines of points over the spectrogram.
import { type KeyboardEvent, useCallback, useEffect, useMemo } from "react";
import { edit, report } from "../actions";
import { type Doc, editedFormants, highestCeiling, isAutomatic } from "../doc/doc";
import { line, medianOf } from "../doc/formants";
import { addPoint, semitones, valueAt, within } from "../doc/points";
import { type Draw, Canvas, plotOf, useLayout } from "../draw/canvas";
import { type SpectrogramSource, drawSpectrogram, loadSpectrogram, spectrogramError, spectrogramTiles } from "../draw/spectrogram";
import { useTheme } from "../draw/theme";
import { drawAxis, drawFormantLine } from "../draw/tracks";
import { engine } from "../engine-instance";
import type { RecordingInfo } from "../engine/types";
import { fixed, plain } from "../format";
import { applyEdits } from "../sound/change";
import { store, useApp, useDoc } from "../store";
import { TimeRange, VoicelessNote } from "./Measurements";
import { SpeakerSelect } from "./Settings";
import { Button, Field, NumberInput, Operation } from "./controls";
import { changeLines, formantKinds, limits, nudge, pointsOf, range, removable, remove, scaleFormants, setMedian } from "./points";

/** The picture reaches at least to the ceiling, so that every formant is in it. */
export const formantTop = (doc: Doc, info: RecordingInfo) =>
  Math.min(Math.max(doc.settings.spectrogram.maxFrequency, highestCeiling(editedFormants(doc))), info.sampleRate / 2);

export function FormantTrack({ info }: { info: RecordingInfo }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const grid = useApp((s) => s.grid);
  const active = useApp((s) => s.point);
  const doc = useDoc();
  const { settings, dynamicRange, formantEdit } = doc;
  const top = formantTop(doc, info);
  const tiles = spectrogramTiles.useVersion();
  const source: SpectrogramSource = useMemo(
    () => ({ info, settings: { ...settings.spectrogram, maxFrequency: top } }),
    [info, settings.spectrogram, top],
  );
  useEffect(() => loadSpectrogram(source, view, plotOf(layout).width * devicePixelRatio), [source, view, layout]);
  const draw = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      const scale = { lo: 0, hi: top };
      drawSpectrogram(g, source, dynamicRange, view, plot, size.height, theme);
      grid.value?.formants.forEach((f, i) => {
        const edited = formantEdit?.lines[i];
        if (edited) drawFormantLine(g, f.frequency, null, scale, view, plot, size.height, theme, true);
        drawFormantLine(g, edited ?? f.frequency, active?.kind === i ? active.index : null, scale, view, plot, size.height, theme);
      });
      drawAxis(g, { side: "left", scale, unit: "Hz", colour: theme.muted }, layout, size, theme);
    },
    [source, dynamicRange, view, layout, theme, grid.value, formantEdit, active, top, tiles],
  );
  const error = spectrogramError(source) ?? grid.error;
  return (
    <div className="edit-track formant-track">
      <Canvas draw={draw} />
      {error && <div className="track-error" role="alert"><p>{error}</p></div>}
    </div>
  );
}

const chosen = () => range(store.get().selection);

/** A point on every formant at the cursor; the lines stay as they are. */
function addPoints(): void {
  const { selection } = store.get();
  const kinds = formantKinds();
  if (selection) changeLines(kinds, kinds.map((k) => addPoint(pointsOf(k)!, selection.from, valueAt(pointsOf(k)!, selection.from, 0), limits(k))));
}

/** Keys that act on formant points. Returns whether the key was used. */
export function formantKey(e: KeyboardEvent): boolean {
  const { point } = store.get();
  if (e.key === "Delete" || e.key === "Backspace") remove(formantKinds());
  else if (e.key === "Enter") addPoints();
  else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
    const r = chosen();
    const steps = e.key === "ArrowUp" ? 1 : -1;
    const kind = typeof point?.kind === "number" ? point.kind : null;
    const at = kind === null ? undefined : pointsOf(kind)?.[point!.index];
    // As with the pointer: a point in the selection takes its whole line there with it.
    if (at && !(r && within(at, r))) nudge(steps);
    else scaleFormants(kind === null ? formantKinds() : [kind], semitones(steps), r);
  } else return false;
  return true;
}

async function simplify(resolution: number): Promise<void> {
  const r = chosen();
  const kinds = formantKinds();
  const lines = await Promise.all(kinds.map(async (k) => {
    const points = pointsOf(k)!;
    const simple = await engine.simplifyPoints(points.filter((p) => within(p, r)), resolution);
    return [...points.filter((p) => !within(p, r)), ...simple].sort((a, b) => a.time - b.time);
  }));
  changeLines(kinds, lines);
}

export function FormantPanel() {
  const doc = useDoc();
  const grid = useApp((s) => s.grid.value);
  const selection = useApp((s) => s.selection);
  const active = useApp((s) => s.point);
  const measured = useApp((s) => s.changedGrid.value);
  const duration = useApp((s) => s.view.duration);
  const r = range(selection);
  const { formantEdit } = doc;
  const settings = editedFormants(doc);
  const lines = grid?.formants.map((_, i) => line(grid, formantEdit, i)) ?? [];
  const gone = lines.reduce((n, points, i) => n + removable(i, points, active, selection).length, 0);
  return (
    <div className="measurements">
      <TimeRange />
      <section>
        <div className="heading"><h3>{r ? "Formants of the selection" : "Formants"}</h3></div>
        <VoicelessNote from={r?.from ?? 0} to={r?.to ?? duration} purpose="to move its formants" />
        <table className="values columns formant-medians">
          <thead>
            <tr>
              <th scope="col">Hz</th><th scope="col">Original</th><th scope="col">New</th>
              <th scope="col"><abbr title="In the result, once it was played or saved">Measured</abbr></th>
            </tr>
          </thead>
          <tbody>
            {lines.map((points, i) => {
              const now = medianOf(points, r);
              return (
                <tr key={i}>
                  <th scope="row">F{i + 1}</th>
                  <td className="original">{fixed(medianOf(grid!.formants[i]!.frequency, r), 0)}</td>
                  <td>
                    {now === null ? "–" : (
                      <NumberInput label={`New F${i + 1}, Hz`} value={Math.round(now)} min={50} max={highestCeiling(settings)} onChange={(v) => setMedian(i, v!, chosen())} />
                    )}
                  </td>
                  <td className="measured">{measured?.formants[i] && fixed(medianOf(measured.formants[i]!.frequency, r), 0)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <Operation unit="×" initial={1.1} min={0.5} max={2} action="Scale all" apply={(v) => scaleFormants(formantKinds(), v, r)} />
        <Operation unit="st" initial={1} min={0} action="Simplify" apply={(v) => void simplify(v).catch(report)} />
        <div className="point-buttons">
          <Button label="Add points" name="Add formant points" disabled={!selection || r !== null || !lines.length} onClick={addPoints} />
          <Button label={gone === 1 ? "Remove point" : "Remove points"} name={`Remove formant point${gone === 1 ? "" : "s"}`} disabled={!gone} onClick={() => remove(formantKinds())} />
          <Button label="Reset" name="Reset formants" disabled={!formantEdit} onClick={() => edit((d) => ({ ...d, formantEdit: null }))} />
        </div>
      </section>
      {formantEdit && <div className="moves"><Button label="Apply to the sound" onClick={() => void applyEdits().catch(report)} /></div>}
      <section>
        <div className="heading"><h3>Formant analysis</h3></div>
        {formantEdit ? <p className="hint">The points come from an analysis with {isAutomatic(settings) ? "the automatic ceiling" : `a ceiling of ${plain(settings.ceiling)} Hz`}. Reset the formants to choose another.</p>
          : <Field label="Speaker">{(id) => <SpeakerSelect id={id} doc={doc} />}</Field>}
      </section>
    </div>
  );
}
