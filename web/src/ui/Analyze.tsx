import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import {
  addBoundary, addTier, changeTiers, deleteTier, dismiss, editLabel, editTiers, finishGesture, focusItem, nameTier, nextItem, removeBoundary, shiftTier,
  targetMark,
} from "../actions";
import { type Draw, type Layout, Canvas, LayoutContext, layoutFor, plotOf, useLayout } from "../draw/canvas";
import { type SpectrogramSource, drawSpectrogram, loadSpectrogram, spectrogramError, spectrogramTiles } from "../draw/spectrogram";
import { type AxisLabels, drawAxis, drawFormantTracks, drawFormants, drawIntensity, drawPitch, drawTier, intensityScale, scaleAround } from "../draw/tracks";
import { type OtherSource, auditoryTiles, drawOther, loadOther, otherError, pieceOf, placed, readAt, rowsOf } from "../draw/auditory";
import { drawn } from "../draw/marks";
import { useTheme } from "../draw/theme";
import type { AnnotationTier, RecordingInfo } from "../engine/types";
import { allMarks, canMerge, clearTexts, duplicateTier, itemAt, itemCount, itemRange, itemText, marks, mergeTiers, moveMark, setText } from "../doc/tiers";
import { candidateAt, drawCandidates, drawCorrected } from "../draw/corrections";
import { apart, correctPitch, correctionScale } from "../sound/correct";
import { fixed } from "../format";
import { marksToZero, openSearch, selectionToZero, tools, useTools } from "../labels/actions";
import { fromCodes } from "../labels/codes";
import { openPauses } from "../labels/pauses";
import { isUnsure } from "../words/realign";
import { openWords, settle, wordTiers, words } from "../words/words";
import { store, useApp, useDoc } from "../store";
import { secondsPerPixel, snap, timeToX } from "../view/timeline";
import { Button, Menu } from "./controls";
import { type Drag, type Point, SNAP, reach, selectionDrag, useTimeGestures } from "./pointer";
import { openTextGridPicker } from "./files";
import { Overview, Playhead, Selection, TimeAxis, Wave, timeKeys, useMarks, useTrackLayout } from "./tracks";

export function Spectrogram({ info, times }: { info: RecordingInfo; times: number[] }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const layers = useApp((s) => s.layers);
  const { settings, dynamicRange } = useDoc();
  const pitch = useApp((s) => s.pitch);
  const formants = useApp((s) => s.formants);
  const intensity = useApp((s) => s.intensity);
  const tiles = spectrogramTiles.useVersion();
  const [pointer, setPointer] = useState<number | null>(null);
  const box = useRef<HTMLDivElement>(null);

  const analysed = useApp((s) => s.recording!.analysed);
  const source: SpectrogramSource = useMemo(() => ({ info: analysed, settings: settings.spectrogram }), [analysed, settings.spectrogram]);
  // A picture in bands of hearing, or of cepstral coefficients, in its place.
  const { picture, auditory } = useDoc();
  const pieces = auditoryTiles.useVersion();
  const other: OtherSource | null = useMemo(
    () => (picture === "spectrogram" ? null : { info: analysed, settings: picture === "mfcc" ? { kind: "mfcc", ...auditory.mfcc } : auditory[picture] }),
    [picture, auditory, analysed],
  );
  const piece = other && layers.spectrogram ? pieceOf(other, view) : null;
  useEffect(() => {
    if (!layers.spectrogram) return;
    if (other) loadOther(other, view);
    else loadSpectrogram(source, view, plotOf(layout).width * devicePixelRatio);
  }, [source, other, view, layout, layers.spectrogram]);

  const correcting = useApp((s) => s.correcting === "pitch");
  const candidates = useApp((s) => s.candidates.value);
  const pitchScale = useMemo(
    () => (correcting ? correctionScale(pitch.value) : pitch.value && scaleAround(pitch.value.hz.filter((v) => !Number.isNaN(v)), 60)),
    [pitch.value, correcting],
  );
  const dbScale = useMemo(() => intensity.value && intensityScale(intensity.value), [intensity.value]);
  // Formants are read on the frequency axis of the spectrogram; without it they get their own.
  const top = settings.spectrogram.maxFrequency;

  const draw = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      // While pitch is corrected, it alone stands out.
      g.globalAlpha = correcting ? 0.3 : 1;
      if (layers.spectrogram && (other ? drawOther(g, other, dynamicRange, view, plot, size.height, theme) : drawSpectrogram(g, source, dynamicRange, view, plot, size.height, theme))) {
        drawn("spectrogram", info.id);
      }
      g.globalAlpha = 1;
      if (correcting && candidates && pitchScale && apart(candidates.axis.dx, view, plot)) drawCandidates(g, candidates, pitchScale, view, plot, size.height, theme);
      if (!correcting && layers.intensity && intensity.value && dbScale) drawIntensity(g, intensity.value, dbScale, view, plot, size.height, theme);
      if (!correcting && layers.formants && formants.value && (!other || piece?.hertz.length)) {
        const { behind, tracked, refused } = formants.value;
        if (behind) drawFormants(g, piece ? placed(behind, piece) : behind, piece ? 1 : top, view, plot, size.height, theme, theme.muted);
        const [d, highest] = piece ? [placed(formants.value, piece), 1] : [formants.value, top];
        if (!refused) (tracked ? drawFormantTracks : drawFormants)(g, d, highest, view, plot, size.height, theme);
      }
      if ((layers.pitch || correcting) && pitch.value && pitchScale) {
        drawPitch(g, pitch.value, pitchScale, view, plot, size.height, theme);
        drawCorrected(g, pitch.value, pitchScale, view, plot, size.height, theme);
      }
      if (pitch.value) drawn("pitch", info.id);
      if (formants.value) drawn("formants", info.id);
      if (intensity.value) drawn("intensity", info.id);
      const axes: AxisLabels[] = [];
      if (piece) axes.push({ side: "left", scale: rowsOf(piece), unit: piece.unit, colour: theme.muted });
      else if (!other && (layers.spectrogram || layers.formants)) axes.push({ side: "left", scale: { lo: 0, hi: top }, unit: "Hz", colour: theme.muted });
      if ((layers.pitch || correcting) && pitchScale) axes.push({ side: "right", scale: pitchScale, unit: "Hz", colour: theme.pitch });
      else if (layers.intensity && dbScale) axes.push({ side: "right", scale: dbScale, unit: "dB", colour: theme.intensity });
      for (const a of axes) drawAxis(g, a, layout, size, theme);
    },
    [info, source, dynamicRange, view, layout, theme, layers, pitch.value, pitchScale, formants.value, intensity.value, dbScale, top, tiles, correcting, candidates, other, piece, pieces],
  );

  const errors = [
    layers.spectrogram && (other ? otherError(other, view) : spectrogramError(source)),
    layers.pitch && pitch.error,
    layers.formants && (formants.error ?? formants.value?.refused),
    layers.intensity && intensity.error,
  ].filter((e, i, all): e is string => !!e && all.indexOf(e) === i);
  const share = pointer !== null && box.current ? 1 - pointer / box.current.clientHeight : null;
  const readout = share === null || (other && !piece) ? null : piece ? readAt(piece, share) : share >= 0 ? `${fixed(top * share, 0)} Hz` : null;

  return (
    <div
      ref={box}
      className="spectrogram-track"
      onPointerMove={(e) => setPointer(e.clientY - box.current!.getBoundingClientRect().top)}
      onPointerLeave={() => setPointer(null)}
    >
      <Canvas draw={draw} over={useMarks(times)} />
      {readout !== null && (layers.spectrogram || layers.formants) && (
        <div className="readout" style={{ top: pointer!, left: layout.left, right: layout.right }}>
          <span>{readout}</span>
        </div>
      )}
      {errors.length > 0 && (
        <div className="track-error" role="alert">
          {errors.map((e) => <p key={e}>{e}</p>)}
        </div>
      )}
    </div>
  );
}

function LabelEditor({ tier, index, layout }: { tier: AnnotationTier; index: number; layout: Layout }) {
  const view = useApp((s) => s.view);
  const focus = useApp((s) => s.focus)!;
  const plot = plotOf(layout);
  const r = itemRange(tier, focus.item);
  const input = useRef<HTMLInputElement>(null);
  const cancelled = useRef(false);
  const text = itemText(tier, focus.item);
  if (!r) return null;
  const least = layout.font * 8;
  const a = Math.max(plot.left, timeToX(view, plot, r.from));
  const b = Math.min(plot.left + plot.width, timeToX(view, plot, r.to));
  const width = Math.min(Math.max(b - a, least), plot.width);
  const left = Math.min(Math.max((a + b - width) / 2, plot.left), plot.left + plot.width - width);
  const commit = () => {
    if (cancelled.current) return;
    editTiers((t) => setText(t, index, focus.item, fromCodes(input.current!.value)));
    settle(tier, focus.item);
  };
  const close = () => {
    store.set({ editingLabel: false });
    document.getElementById("tracks")?.focus({ preventScroll: true });
  };
  return (
    <input
      ref={input}
      key={focus.item}
      className="label-editor"
      aria-label={`Label, ${tier.name}`}
      style={{ left, width }}
      defaultValue={text}
      autoFocus
      autoComplete="off"
      spellCheck={false}
      onFocus={(e) => e.target.select()}
      onInput={(e) => {
        // \sh becomes ʃ as soon as it is complete.
        const field = e.currentTarget;
        const at = field.selectionStart ?? 0;
        const code = field.value.slice(at - 3, at);
        const symbol = code[0] === "\\" && !(e.nativeEvent as InputEvent).isComposing ? fromCodes(code) : code;
        if (symbol !== code) field.setRangeText(symbol, at - 3, at, "end");
      }}
      onBlur={() => {
        commit();
        store.set((s) => (s.focus === focus ? { editingLabel: false } : {}));
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") {
          e.preventDefault();
          commit();
          cancelled.current = true;
          close();
        } else if (e.key === "Escape") {
          cancelled.current = true;
          close();
        } else if (e.key === "Tab") {
          commit();
          cancelled.current = true;
          if (nextItem(e.shiftKey ? -1 : 1)) {
            e.preventDefault();
            store.set({ editingLabel: true });
          } else store.set({ editingLabel: false });
        }
      }}
    />
  );
}

function TierName({ tier, index, count }: { tier: AnnotationTier; index: number; count: number }) {
  const [renaming, setRenaming] = useState(false);
  const mergeable = canMerge(useDoc().tiers, index, index + 1);
  if (renaming) {
    return (
      <input
        className="tier-name"
        aria-label="Tier name"
        defaultValue={tier.name}
        autoFocus
        onFocus={(e) => e.target.select()}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") e.currentTarget.value = tier.name;
          if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
        }}
        onBlur={(e) => {
          const name = e.target.value.trim();
          if (name) nameTier(index, name);
          setRenaming(false);
        }}
      />
    );
  }
  return (
    <Menu
      label={tier.name || "Unnamed tier"}
      className="tier-name"
      groups={[
        {
          items: [
            { label: "Rename", onSelect: () => setTimeout(() => setRenaming(true)) },
            { label: "Duplicate", onSelect: () => changeTiers((t) => duplicateTier(t, index), index + 1) },
            ...(mergeable ? [{ label: "Merge with the tier below", onSelect: () => changeTiers((t) => mergeTiers(t, index, index + 1), index) }] : []),
            { label: "Move up", disabled: index === 0, onSelect: () => shiftTier(index, -1) },
            { label: "Move down", disabled: index === count - 1, onSelect: () => shiftTier(index, 1) },
          ],
        },
        {
          items: [
            { label: "Find and count labels", onSelect: () => openSearch({ tier: index }) },
            { label: "Remove all text", onSelect: () => changeTiers((t) => clearTexts(t, index), index) },
            { label: tier.type === "points" ? "Move points to zero crossings" : "Move boundaries to zero crossings", onSelect: () => void marksToZero(index) },
          ],
        },
        { items: [{ label: "Delete tier", onSelect: () => deleteTier(index) }] },
      ]}
    />
  );
}

function TierRow({ tier, index, count }: { tier: AnnotationTier; index: number; count: number }) {
  const layout = useLayout();
  const theme = useTheme();
  const view = useApp((s) => s.view);
  const focus = useApp((s) => s.focus);
  const editing = useApp((s) => s.editingLabel);
  const mine = focus?.tier === index ? focus : null;
  const labelled = useDoc().words;
  const unsure = labelled?.words === tier.name && labelled.unsure?.length ? labelled.unsure : undefined;
  const draw = useCallback<Draw>(
    (g, size) => drawTier(g, tier, mine, view, layout, size, theme, unsure && ((v) => isUnsure(unsure, v))),
    [tier, mine, view, layout, theme, unsure],
  );
  return (
    <div className={`tier${layout.left ? "" : " stacked"}${mine ? " current" : ""}`} data-tier={index}>
      <div className="tier-head" style={layout.left ? { width: layout.left } : undefined}>
        <TierName tier={tier} index={index} count={count} />
      </div>
      <Canvas draw={draw} className={`tier-body ${tier.type}`} caption={tier.name} />
      {mine && editing && <LabelEditor tier={tier} index={index} layout={layout} />}
    </div>
  );
}

/** Dragging a boundary, or selecting an interval or point. */
function tierDrag(p: Point, index: number, layout: Layout): Drag {
  const { view, history } = store.get();
  const plot = plotOf(layout);
  const tiers = history!.present.tiers;
  const tier = tiers[index]!;
  const near = reach(p.touch) * secondsPerPixel(view, plot);
  const times = marks(tier);
  const nearest = times.reduce((best, t, i) => (best < 0 || Math.abs(t - p.time) < Math.abs(times[best]! - p.time) ? i : best), -1);
  if (nearest >= 0 && Math.abs(times[nearest]! - p.time) <= near) {
    const item = tier.type === "points" ? nearest : nearest + 1;
    const before = store.get().focus;
    store.set({ focus: { tier: index, item, mark: nearest }, editingLabel: false });
    const gesture = `boundary ${performance.now()}`;
    // If one of the two intervals beside it is selected, it stays so, and its measurements follow.
    const chosen = store.get().selection;
    const beside = tier.type === "points" || !chosen ? undefined : [nearest, nearest + 1].find((i) => {
      const r = itemRange(tier, i);
      return r && r.from === chosen.from && r.to === chosen.to;
    });
    return {
      move: (q) => {
        const v = store.get().view;
        const s = beside === undefined ? store.get().selection : null;
        const targets = [...allMarks(tiers, index), ...(s ? [s.from, s.to] : [])];
        const t = q.shift ? q.time : snap(q.time, targets, SNAP * secondsPerPixel(v, plot));
        editTiers((all) => moveMark(all, index, nearest, t, v.duration, q.shift), gesture);
        if (beside !== undefined) store.set({ selection: itemRange(store.get().history!.present.tiers[index]!, beside) });
      },
      end: () => finishGesture(),
      cancel: () => {
        editTiers(() => tiers, gesture);
        finishGesture();
        store.set({ focus: before, selection: chosen });
      },
    };
  }
  const item = itemAt(tier, p.time);
  if (tier.type === "intervals") focusItem(index, item);
  else {
    store.set({ focus: { tier: index, item: -1, mark: null }, editingLabel: false });
    return selectionDrag(p, layout, allMarks(tiers));
  }
  let selecting: Drag | null = null;
  return {
    move: (q) => (selecting ??= selectionDrag({ ...p, shift: false }, layout, allMarks(tiers))).move(q),
    end: (moved, q) => moved && selecting?.end(moved, q),
    cancel: () => selecting?.cancel?.(),
  };
}

const NO_TIMES: number[] = [];

export function Analyze({ info }: { info: RecordingInfo }) {
  const stage = useRef<HTMLDivElement>(null);
  const [area, setArea] = useState<HTMLDivElement | null>(null);
  const layout = useTrackLayout(stage, layoutFor);
  const { tiers } = useDoc();
  const focus = useApp((s) => s.focus);
  const selection = useApp((s) => s.selection);
  const current = focus ? tiers[focus.tier] : undefined;
  const times = useMemo(() => (current ? marks(current) : NO_TIMES), [current]);

  const candidateUnder = (p: Point) => {
    const { correcting, candidates, pitch, view } = store.get();
    const track = area!.querySelector(".spectrogram-track")!.getBoundingClientRect();
    const y = p.y + area!.getBoundingClientRect().top - track.top;
    const plot = plotOf(layout!);
    if (correcting !== "pitch" || !candidates.value || y < 0 || y > track.height || !apart(candidates.value.axis.dx, view, plot)) return null;
    return candidateAt(candidates.value, correctionScale(pitch.value), view, plot, track.height, p.x, y, reach(p.touch) + 3);
  };

  useTimeGestures(area, layout, (p) => {
    dismiss();
    const row = [...area!.querySelectorAll<HTMLElement>("[data-tier]")].find((el) => {
      const r = el.getBoundingClientRect();
      const y = p.y + area!.getBoundingClientRect().top;
      return y >= r.top && y < r.bottom;
    });
    if (row) return tierDrag(p, Number(row.dataset.tier), layout!);
    if (store.get().editingLabel) store.set({ editingLabel: false });
    const select = () => selectionDrag(p, layout!, allMarks(store.get().history!.present.tiers));
    const chosen = candidateUnder(p);
    if (!chosen) return select();
    // A click chooses the candidate; a drag from there selects as always.
    let drag: Drag | null = null;
    return {
      move: (q) => (drag ??= select()).move(q),
      end: (moved, q) => (moved ? drag?.end(moved, q) : correctPitch({ choose: chosen })),
      cancel: () => drag?.cancel?.(),
    };
  });

  const item = current && focus && focus.item >= 0 && focus.item < itemCount(current) ? itemText(current, focus.item) : null;
  const spoken =
    (selection
      ? selection.from === selection.to
        ? `Cursor at ${fixed(selection.from, 3)} s`
        : `Selected ${fixed(selection.from, 3)} to ${fixed(selection.to, 3)} s`
      : "Nothing selected") + (current ? `. Tier ${current.name}${item !== null ? `, label ${item || "empty"}` : ""}` : "");

  return (
    <div className="stage" ref={stage}>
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
            aria-label="Waveform, spectrogram and tiers"
            aria-describedby="position"
            onDoubleClick={(e) => {
              // The area has captured the pointer and is the target of the event.
              if (document.elementsFromPoint(e.clientX, e.clientY).some((el) => el.closest(".tier-body"))) editLabel();
            }}
            onKeyDown={(e) => {
              if (e.target !== e.currentTarget) return;
              if (e.key === "Tab" && focus && focus.item >= 0 && !e.ctrlKey) {
                if (nextItem(e.shiftKey ? -1 : 1)) e.preventDefault();
              } else if (e.key === "Enter") {
                e.preventDefault();
                addBoundary();
              } else if (e.key === "F2") {
                e.preventDefault();
                editLabel();
              } else if (e.key === "Delete" || e.key === "Backspace") removeBoundary();
              else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && tiers.length) {
                e.preventDefault();
                const next = Math.min(Math.max((focus?.tier ?? 0) + (e.key === "ArrowUp" ? -1 : 1), 0), tiers.length - 1);
                const at = selection?.from ?? 0;
                store.set({ focus: { tier: next, item: itemAt(tiers[next]!, at), mark: null } });
              } else if (timeKeys(e)) e.preventDefault();
            }}
          >
            <Wave info={info} marks={times} pulses className="wave" />
            <Spectrogram info={info} times={times} />
            {tiers.length > 0 && (
              <div className="tiers">
                {tiers.map((t, i) => <TierRow key={i} tier={t} index={i} count={tiers.length} />)}
              </div>
            )}
            <Selection />
            <Playhead />
          </div>
          <TimeAxis />
          <div id="position" className="hidden" aria-live="polite">{spoken}</div>
        </LayoutContext>
      )}
    </div>
  );
}

export function AnnotationBar({ narrow }: { narrow: boolean }) {
  const { tiers } = useDoc();
  const focus = useApp((s) => s.focus);
  const selection = useApp((s) => s.selection);
  const current = focus ? tiers[focus.tier] : undefined;
  const points = current?.type === "points";
  const target = useApp(targetMark);
  const { symbols } = useTools();
  const mark = points ? "point" : "boundary";
  const { open } = useSyncExternalStore(words.subscribe, words.get);
  const labelled = wordTiers(tiers, useDoc().words);
  return (
    <div className="bar annotation" role="toolbar" aria-label="Annotation">
      <Menu
        label="Add tier"
        icon={narrow && tiers.length ? "tier" : undefined}
        bare={narrow && tiers.length > 0}
        groups={[
          {
            items: [
              { label: "Words and phones", onSelect: openWords },
              { label: "Interval tier", onSelect: () => addTier("intervals") },
              { label: "Point tier", onSelect: () => addTier("points") },
              { label: "Pauses", onSelect: openPauses },
              { label: "Open TextGrid…", onSelect: openTextGridPicker },
            ],
          },
        ]}
      />
      {!labelled && !open && (!narrow || !tiers.length) && <Button label="Label words" onClick={openWords} />}
      {tiers.length > 0 && (
        <>
          <Button icon="boundary" label={`Add ${mark}`} bare={narrow} keys="Enter" disabled={!selection} onClick={addBoundary} />
          <Button icon="remove" label={`Remove ${mark}`} bare={narrow} keys="Delete" disabled={target === null} onClick={removeBoundary} />
          <Button icon="label" label="Edit label" bare={narrow} keys="F2" disabled={!current || focus!.item < 0} onClick={editLabel} />
          <Menu
            label="More"
            icon="more"
            bare={narrow}
            groups={[
              {
                items: [
                  { label: "Find and count labels", detail: "Ctrl F", onSelect: () => openSearch() },
                  { label: "Phonetic symbols", checked: symbols, onSelect: () => tools.set({ symbols: !symbols }) },
                ],
              },
              {
                items: [
                  { label: `Move ${mark} to zero crossing`, disabled: target === null, onSelect: () => void marksToZero(focus!.tier, target!) },
                  { label: selection && selection.to > selection.from ? "Move selection to zero crossings" : "Move cursor to zero crossing", disabled: !selection, onSelect: () => void selectionToZero() },
                ],
              },
            ]}
          />
        </>
      )}
    </div>
  );
}
