// One trial in doubt after the other: why, the ready fixes, the edges to drag.
import { type PointerEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { position } from "../audio/player";
import { Canvas, type Draw, layoutFor, plotOf, useSize } from "../draw/canvas";
import { useTheme } from "../draw/theme";
import { drawAxis, drawTimeAxis } from "../draw/tracks";
import { fixed } from "../format";
import { Button, NumberInput } from "../ui/controls";
import { type View, secondsPerPixel, timeToX, wholeView, windowAt, xToTime, zoomAt } from "../view/timeline";
import { pictureKey, sounds, spectrograms, trackKey, tracks as trackCache, useBrightness, useLoudness, viewKey, views, wantPictures, wantSounds, wantTracks, wantViews } from "./data";
import { type Fix, type Group, type Measurement, type Settings, type Tracks, type TrialSettings, type TrialView, applyRemedy } from "./engine/types";
import { useKeys } from "./keys";
import { analysisOf, isNote, median, same } from "./model";
import { topOf } from "./Order";
import { around, drawEdges, drawOther, drawSound, drawTracks, drawWave } from "./picture";
import { Plane } from "./Plane";
import { Provisional } from "./Provisional";
import {
  accept, applyToGroup, chooseOrder, goOn, goTo, infoOf, isReviewed, markBad, move, nextTrial, openTrials, play, setStep, setTrial, stop, store, theEngine, undecided, upcoming, useSettings,
  useTrials,
} from "./session";

const LEAST = 0.01;
const OTHERS = 8;
/** Trials drawn at first when one fix is for many. */
const SOME = 24;

/** Other trials of the same word that nobody marked, nearest in time first. */
function othersOf(trial: number, settings: Settings): number[] {
  const { word } = infoOf(trial)!;
  return store.get().session!.trials
    .filter((t) => t.word === word && t.trial !== trial && !t.problem && !settings.trials[t.trial]?.bad)
    .map((t) => t.trial)
    .sort((a, b) => Math.abs(a - trial) - Math.abs(b - trial))
    .slice(0, OTHERS);
}

interface Shown {
  measurement: Measurement;
  tracks: Tracks;
}

export function Check() {
  const trial = useTrials((s) => s.trial);
  const [group, setGroup] = useState<Group | null>(null);
  useEffect(() => setGroup(null), [trial]);
  if (group) return <Together key={group.id} group={group} onClose={() => setGroup(null)} />;
  return trial === null || !infoOf(trial) ? <Nothing /> : <Trial key={trial} trial={trial} onGroup={setGroup} />;
}

function Nothing() {
  const progress = useTrials((s) => s.progress);
  const reviewed = useTrials(isReviewed);
  const next = useTrials((s) => (s.history ? nextTrial(s) : null));
  const accepted = useTrials((s) => s.history!.present.accepted);
  const vowels = useTrials((s) => s.session!.vowels);
  const busy = !reviewed || progress.analysed < progress.total;
  const undecided = vowels.filter((v) => !accepted[v.vowel]).map((v) => v.vowel);
  // Trials that come into doubt while the analysis goes on appear by themselves.
  useEffect(() => {
    if (next !== null) goTo(next);
  }, [next]);
  const on = () => (undecided.length ? chooseOrder() : setStep("overview"));
  useKeys({ Enter: () => !busy && on() });
  return (
    <main>
      <div className="message" role="status">
        <span className="text">{busy ? (progress.analysed < progress.total ? `Analysed ${progress.analysed} of ${progress.total} trials.` : "Looking for trials in doubt…") : "No trial is in doubt."}</span>
        {!busy && <Button label={undecided.length ? `Choose the LPC order for ${undecided.join(", ")}` : "Overview"} keys="Enter" primary onClick={on} />}
      </div>
    </main>
  );
}

function Trial({ trial, onGroup }: { trial: number; onGroup: (g: Group) => void }) {
  const settings = useSettings();
  const info = infoOf(trial)!;
  const review = useTrials((s) => s.review);
  const open = useTrials(useMemo(() => {
    let last: { settings: Settings; review: unknown; n: number } | null = null;
    return (s) => {
      if (last?.settings !== s.history!.present.settings || last.review !== s.review) last = { settings: s.history!.present.settings, review: s.review, n: openTrials(s).length };
      return last.n;
    };
  }, []));
  const next = useTrials((s) => nextTrial(s));
  views.useVersion();
  const own = settings.trials[trial] ?? {};
  const view = views.get(viewKey(settings, trial));
  const failed = views.error(viewKey(settings, trial));

  // The fixes keep their numbers during a visit, also after one of them was chosen.
  const [basis, setBasis] = useState<{ settings: TrialSettings; view: TrialView } | null>(null);
  if (view && basis?.view !== view && (!basis || same(analysisOf(basis.settings), analysisOf(own)))) setBasis({ settings: basis?.settings ?? own, view });

  // While an edge is dragged: its place, and the track as soon as it is computed.
  const [draft, setDraft] = useState<TrialSettings | null>(null);
  const [preview, setPreview] = useState<Shown | null>(null);
  const settingsNow = useRef(settings);
  settingsNow.current = settings;
  const tryOut = (next: TrialSettings) => {
    setDraft(next);
    const s = settingsNow.current;
    theEngine().preview(trial, { ...s, trials: { ...s.trials, [trial]: next } }).then(setPreview, () => {});
  };
  const keep = (next: TrialSettings) => {
    setDraft(null);
    setTrial(trial, next);
  };

  // Fixes take a moment; the track at the present settings does not wait for them.
  const [quick, setQuick] = useState<{ key: string; shown: Shown } | null>(null);
  const key = viewKey(settings, trial);
  useEffect(() => {
    if (views.get(key)) return;
    let current = true;
    theEngine().preview(trial, settings).then((shown) => current && setQuick({ key, shown }), () => {});
    return () => void (current = false);
  }, [key]);

  const chosen = basis?.view.fixes.findIndex((f) => same(f.settings, analysisOnly(own))) ?? -1;
  const fix = chosen >= 0 ? basis!.view.fixes[chosen] : undefined;
  const last = useRef<Shown | null>(null);
  const shown: Shown | null = (draft && preview) || view || fix || (quick?.key === key && quick.shown) || preview || last.current;
  last.current = shown;
  useEffect(() => {
    if (!draft) setPreview(null);
  }, [view]);

  const others = useMemo(() => othersOf(trial, settings), [trial, settings]);
  const nlpc = settings.vowels[info.vowel]!.nlpc;
  useEffect(() => {
    const ahead = upcoming(store.get(), 4);
    wantViews(settings, [trial, ...ahead]);
    wantPictures([trial, ...ahead]);
    wantSounds([trial, ...ahead]);
    wantTracks(settings, [...others, ...ahead.slice(0, 1).flatMap((t) => othersOf(t, settings))].map((t) => ({ trial: t, orders: [settings.vowels[infoOf(t)!.vowel]!.nlpc] })));
  }, [trial, next, settings, others]);

  // After a fix helped here, the same one is still offered for the rest.
  const held = useRef<Group | null>(null);
  const fresh = useTrials(isReviewed);
  const offer = useMemo(() => {
    if (!fresh) return (held.current = null);
    const now = review?.groups.find((g) => g.remedy && !isForVowel(g) && g.trials.length > 2 && g.trials.includes(trial));
    if (now) return (held.current = now);
    if (!held.current) return null;
    const open = new Set(openTrials(store.get()));
    const trials = held.current.trials.filter((t) => t !== trial && open.has(t));
    return trials.length > 1 ? { ...held.current, trials } : null;
  }, [review, trial, fresh]);
  // Suggested edges for a whole vowel come first: they settle most trials at once. They depend on the order.
  const accepted = useTrials((s) => !undecided(s).includes(info.vowel) || s.ordersFromFiles);
  const edges = (fresh && accepted && review?.groups.find((g) => isForVowel(g) && g.vowel === info.vowel)) || null;
  const choose = (n: number) => {
    if (!basis) return;
    if (n === 0) return setTrial(trial, basis.settings);
    const f = basis.view.fixes[n - 1];
    if (f) setTrial(trial, f.settings, f.reason);
  };
  const bad = () => {
    markBad([trial], !own.bad);
    if (!own.bad) goOn();
  };
  const vowel = shown?.measurement;
  const listen = (range?: { from: number; to: number }) => (store.get().playing ? stop() : void play(trial, range));
  const ofVowel = () => vowel?.onset != null && vowel.offset != null && listen({ from: vowel.onset, to: vowel.offset });
  // What Enter does, on the blue button. Nothing is decided before it was on the screen.
  // A fix that takes the stated doubt away comes before accepting, so that pressing Enter through the list does not approve
  // what needed a fix. Where no fix does, the trial may well be right as it is: unusual is not wrong.
  const decided = !!own.bad || !!own.checked;
  const untried = !decided && !draft && basis !== null && same(analysisOf(own), analysisOf(basis.settings));
  const silent = !decided && !draft && shown !== null && shown.measurement.onset === null;
  // Speech may be too quiet for the threshold; then a fix finds the vowel, and the trial must not be lost by pressing Enter.
  const rescue = silent ? (basis?.view.fixes.findIndex((f) => f.measurement.onset !== null && f.measurement.f1 !== null && !f.settings.bad) ?? -1) : -1;
  const better = untried ? Math.max(basis.view.fixes.findIndex((f) => f.resolves), rescue) : -1;
  const main = better >= 0 ? "fix" : silent && basis !== null ? "bad" : "accept";
  const take = decided ? goOn : () => accept(trial);
  const fixes = basis?.view.fixes.length ?? 0;
  const ready = decided || (shown !== null && (basis !== null || !!failed || !same(own, {})));
  const enter = { fix: () => choose(better + 1), bad, accept: take }[main];
  useKeys({
    Enter: () => ready && enter(), a: () => ready && take(), b: bad, digit: choose, " ": () => listen(), v: ofVowel, g: () => (edges ?? offer) && onGroup((edges ?? offer)!),
    ArrowLeft: () => move(-1), ArrowRight: () => move(1), ArrowUp: () => move(-1), ArrowDown: () => move(1),
  });

  const known = (view ?? basis?.view)?.doubts ?? review?.queue.find((q) => q.trial === trial)?.doubts ?? [];
  const doubts = known.filter((d) => !isNote(d));
  const state = own.bad ? "Marked as bad." : own.checked ? "Accepted." : view && !doubts.length ? "No doubts." : "";
  return (
    <>
      <main className="check">
        <div className="bar" role="toolbar" aria-label="Decision">
          <Button label={decided ? "Next" : chosen >= 0 && !untried ? `Accept fix ${chosen + 1}` : "Accept trial"} alternative="Accept fix 1" keys={main === "accept" ? "Enter" : "A"} primary={main === "accept"} disabled={!ready} onClick={take} />
          <Button label={own.bad ? "Not bad" : "Mark as bad"} alternative="Mark as bad" keys={main === "bad" ? "Enter" : "B"} primary={main === "bad"} onClick={bad} />
          <Button label={`Choose fix ${Math.max(better, 0) + 1}`} keys={main === "fix" ? "Enter" : "1"} primary={main === "fix"} disabled={!untried || !fixes} onClick={() => choose(Math.max(better, 0) + 1)} />
          <Button icon="play" label="Play" bare keys="Space" onClick={() => listen()} />
          <h2>{trial} {info.word}</h2>
          <span className="detail">{info.vowel}, LPC order {own.nlpc ?? nlpc}{own.nlpc ? " (this trial only)" : ""}</span>
          <span className="space" />
          <span className="detail" role="status">{open} left</span>
        </div>
        <Provisional vowel={info.vowel} />
        {edges && (
          <div className="provisional">
            <span className="text">{edges.title}.</span>
            <Button label="Suggested edges" keys="G" onClick={() => onGroup(edges)} />
          </div>
        )}
        <Reasons key={trial} state={state} doubts={doubts.map((d) => d.reason)} notes={known.filter(isNote).map((d) => d.reason)} problem={failed ?? info.problem}>
          {offer && !edges && <button type="button" className="link" title={offer.title} onClick={() => onGroup(offer)}>One fix for {offer.trials.length} trials (G)</button>}
        </Reasons>
        <Picture trial={trial} shown={shown} settings={settings} own={draft ?? own} others={others} onTry={tryOut} onKeep={keep} />
        {!failed && <Fixes trial={trial} basis={basis} chosen={own.bad ? -2 : same(own, basis?.settings ?? {}) || same(analysisOnly(own), analysisOnly(basis?.settings ?? {})) ? -1 : chosen} settings={settings} onChoose={choose} />}
      </main>
      <aside className="panel" aria-label="Vowel plane and values">
        <Plane vowel={info.vowel} trial={trial} measurement={shown?.measurement ?? null} />
        <Values trial={trial} own={own} measurement={shown?.measurement ?? null} onChange={(next) => setTrial(trial, next)} />
      </aside>
    </>
  );
}

/** Edges for all trials of a vowel, rather than a fix for some that share a fault. */
const isForVowel = (g: Group) => g.kind === "edges" && g.remedy !== null;

/** Always as high as two lines, so that nothing below moves from trial to trial. */
function Reasons({ state, doubts, notes, problem, children }: { state: string; doubts: string[]; notes: string[]; problem: string | null; children: ReactNode }) {
  const [all, setAll] = useState(false);
  const [first, second] = doubts;
  const more = [...doubts.slice(2), ...notes];
  return (
    <div className="reasons">
      <p>{state && <b>{state} </b>}{problem ? <span className="problem">{problem}</span> : first && `${first}.`}</p>
      <p>
        {second && <span className="detail">{second}.</span>}
        {more.length > 0 && <button type="button" className="link" aria-expanded={all} onClick={() => setAll(!all)}>{more.length} more</button>}
        {children}
      </p>
      {all && <ul onClick={() => setAll(false)}>{[...doubts, ...notes].map((d, i) => <li key={i} className={i < doubts.length ? "" : "detail"}>{d}.</li>)}</ul>}
    </div>
  );
}

/** For comparison with a fix: what a person said about the trial does not count, except "bad". */
const analysisOnly = (t: TrialSettings): TrialSettings => (t.bad ? { ...analysisOf(t), bad: true } : analysisOf(t));

function Picture({ trial, shown, settings, own, others, onTry, onKeep }: {
  trial: number;
  shown: Shown | null;
  settings: Settings;
  own: TrialSettings;
  others: number[];
  onTry: (next: TrialSettings) => void;
  onKeep: (next: TrialSettings) => void;
}) {
  const theme = useTheme();
  const box = useRef<HTMLDivElement>(null);
  const size = useSize(box);
  const session = useTrials((s) => s.session)!;
  const sound = useTrials((s) => s.sketches.get(trial)?.sound);
  const playing = useTrials((s) => s.playing);
  const review = useTrials((s) => s.review);
  const pictures = spectrograms.useVersion();
  const samples = sounds.useVersion();
  const tracked = trackCache.useVersion();
  const typical = useBrightness();
  const loud = useLoudness();
  const { duration } = infoOf(trial)!;
  const layout = useMemo(() => layoutFor(size?.width ?? 0), [size?.width]);
  const plot = plotOf(layout);
  const m = shown?.measurement;
  const onset = own.onset ?? m?.onset ?? null;
  const offset = own.offset ?? m?.offset ?? null;
  const top = topOf(settings.voice);

  const standard = (): View => {
    if (!sound) return wholeView(duration);
    const from = Math.max(0, Math.min(sound.from, onset ?? Infinity) - 0.03);
    return { duration, from, to: Math.min(duration, Math.max(sound.to, offset ?? 0) + 0.03) };
  };
  const [zoomed, setView] = useState<View | null>(null);
  const [first] = useState(standard);
  const view = zoomed ?? (sound ? first : wholeView(duration));
  const viewNow = useRef(view);
  viewNow.current = view;
  const zoom = (f: number) => setView(zoomAt(view, f, onset !== null && offset !== null ? (onset + offset) / 2 : (view.from + view.to) / 2));
  useKeys({ "+": () => zoom(1.5), "=": () => zoom(1.5), "-": () => zoom(1 / 1.5) });

  useEffect(() => {
    const el = box.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const v = viewNow.current;
      const plot = plotOf(layoutFor(el.clientWidth));
      const x = e.clientX - el.getBoundingClientRect().left;
      if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) setView(windowAt(duration, v.from + e.deltaX * secondsPerPixel(v, plot), v.to - v.from));
      else setView(zoomAt(v, Math.exp(-Math.max(-120, Math.min(120, e.deltaY)) * 0.003), xToTime(v, plot, x)));
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, [duration]);

  const level = useMemo(() => sounds.get(pictureKey(trial))?.reduce((a, v) => Math.max(a, Math.abs(v)), loud) ?? 1, [trial, samples, loud]);
  const wave: Draw = useMemo(() => (g, { height }) => {
    const s = sounds.get(pictureKey(trial));
    if (s) drawWave(g, s, session.sampleRate, level, view, plotOf(layout), height, theme.wave);
  }, [trial, samples, view, layout, theme, level]);
  const back: Draw = useMemo(() => (g, s) => {
    const data = spectrograms.get(pictureKey(trial));
    if (data && typical !== null) drawSound(g, data, typical, top, view, plotOf(layout), s.height, theme);
    drawAxis(g, { side: "left", scale: { lo: 0, hi: top }, unit: "Hz", colour: theme.muted }, layout, s, theme);
  }, [trial, pictures, typical, view, layout, theme, top]);
  const measured = useMemo(() => new Map(review?.measurements.flatMap((x) => (x ? [[x.trial, x] as const] : []))), [review]);
  const over: Draw = useMemo(() => (g, { height }) => {
    const plot = plotOf(layout);
    const { nlpc } = settings.vowels[infoOf(trial)!.vowel]!;
    if (onset !== null) {
      for (const o of others) {
        const t = trackCache.get(trackKey(settings, o, [nlpc]));
        const e = measured.get(o);
        if (t && e && e.onset !== null && e.offset !== null) drawOther(g, t, { onset: e.onset, offset: e.offset }, onset, top, view, plot, height, theme);
      }
    }
    if (shown) drawTracks(g, shown.tracks, shown.measurement.used.nlpc, { onset, offset, top }, view, plot, height, theme);
  }, [shown, onset, offset, others, tracked, measured, settings, view, layout, theme, top]);
  const axis: Draw = useMemo(() => (g, s) => drawTimeAxis(g, view, layout, s, theme), [view, layout, theme]);

  // Dragging: an edge, or a new vowel where none was found.
  const drag = useRef<{ fixed: number; offset: number } | null>(null);
  const timeOf = (e: PointerEvent) => xToTime(view, plot, e.clientX - box.current!.getBoundingClientRect().left);
  const latestTry = useRef<TrialSettings | null>(null);
  const put = (a: number, b: number) => {
    const [from, to] = a < b ? [a, b] : [b, a];
    if (to - from < LEAST) return;
    latestTry.current = { ...analysisOf(own), onset: Math.max(0, from), offset: Math.min(duration, to) };
    onTry(latestTry.current);
  };
  const begin = (e: PointerEvent, edge: "onset" | "offset" | null) => {
    if (e.button !== 0) return;
    if (edge === null && onset !== null) return;
    e.stopPropagation();
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    latestTry.current = null;
    const t = timeOf(e);
    drag.current = edge === null ? { fixed: t, offset: 0 } : { fixed: edge === "onset" ? offset! : onset!, offset: (edge === "onset" ? onset! : offset!) - t };
  };
  const during = (e: PointerEvent) => {
    if (drag.current) put(drag.current.fixed, timeOf(e) + drag.current.offset);
  };
  const end = () => {
    if (drag.current && latestTry.current) onKeep(latestTry.current);
    drag.current = null;
  };
  const nudge = (edge: "onset" | "offset", by: number) => {
    const [a, b] = edge === "onset" ? [onset! + by, offset!] : [onset!, offset! + by];
    if (b - a >= LEAST && a >= 0 && b <= duration) onKeep({ ...analysisOf(own), onset: a, offset: b });
  };
  const handles = onset === null || offset === null ? [] : ([["onset", onset, "Vowel onset"], ["offset", offset, "Vowel offset"]] as const);

  return (
    <div ref={box} className={`stage picture${onset === null ? " unmarked" : ""}`} onPointerDown={(e) => begin(e, null)} onPointerMove={during} onPointerUp={end} onPointerCancel={end} onDoubleClick={() => setView(null)}>
      <Canvas draw={wave} className="wave" />
      <Canvas draw={back} over={over} className="spectrum-track" />
      <Canvas draw={axis} className="time-axis" />
      <div className="overlay" style={{ left: plot.left, width: plot.width }}>
        {handles.map(([edge, t, label]) => (
          <div
            key={edge}
            className={`edge ${edge}`}
            role="slider"
            tabIndex={0}
            aria-label={label}
            aria-valuemin={0}
            aria-valuemax={duration}
            aria-valuenow={Number(t.toFixed(3))}
            aria-valuetext={`${t.toFixed(3)} s`}
            title={label}
            style={{ left: timeToX(view, { left: 0, width: plot.width }, t) }}
            onPointerDown={(e) => begin(e, edge)}
            onKeyDown={(e) => {
              const by = { ArrowLeft: -0.003, ArrowRight: 0.003 }[e.key];
              if (!by) return;
              e.preventDefault();
              e.stopPropagation();
              nudge(edge, by * (e.shiftKey ? 5 : 1));
            }}
          />
        ))}
        {playing?.trial === trial && <Playhead from={playing.from} view={view} width={plot.width} />}
      </div>
      {onset === null && shown && <p className="hint">No vowel found. If there is one, drag across it.</p>}
    </div>
  );
}

function Playhead({ from, view, width }: { from: number; view: View; width: number }) {
  const line = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let id = 0;
    const frame = () => {
      const t = position();
      if (line.current && t !== null) line.current.style.transform = `translateX(${timeToX(view, { left: 0, width }, from + t)}px)`;
      id = requestAnimationFrame(frame);
    };
    frame();
    return () => cancelAnimationFrame(id);
  }, [from, view, width]);
  return <div ref={line} className="playhead" />;
}

/** A trial's vowel in small, with a track. */
function Small({ trial, shown, before, settings }: { trial: number; shown: Shown | null; before?: Shown | null; settings: Settings }) {
  const theme = useTheme();
  const pictures = spectrograms.useVersion();
  const typical = useBrightness();
  const draw: Draw = useMemo(() => (g, { width, height }) => {
    const { duration } = infoOf(trial)!;
    const m = shown?.measurement;
    const b = before?.measurement ?? m;
    const from = Math.min(m?.onset ?? Infinity, b?.onset ?? Infinity);
    const to = Math.max(m?.offset ?? -1, b?.offset ?? -1);
    const sound = store.get().sketches.get(trial)?.sound ?? { from: 0, to: duration };
    const view = around(Number.isFinite(from) ? from : null, to > 0 ? to : null, sound, duration, 0.05);
    const plot = { left: 0, width };
    const top = topOf(settings.voice);
    const data = spectrograms.get(pictureKey(trial));
    if (data && typical !== null) drawSound(g, data, typical, top, view, plot, height, theme);
    const old = before?.measurement;
    if (before && old?.onset != null && old.offset !== null) drawOther(g, before.tracks, { onset: old.onset, offset: old.offset! }, old.onset, top, view, plot, height, theme);
    if (m) {
      drawTracks(g, shown!.tracks, m.used.nlpc, { onset: m.onset, offset: m.offset, top, small: true }, view, plot, height, theme);
      drawEdges(g, [m.onset, m.offset], view, plot, height, theme);
    }
  }, [trial, shown, before, theme, pictures, typical, settings.voice]);
  return <Canvas draw={draw} />;
}

function Fixes({ trial, basis, chosen, settings, onChoose }: {
  trial: number;
  basis: { settings: TrialSettings; view: TrialView } | null;
  /** -1: as it was; -2: none of these. */
  chosen: number;
  settings: Settings;
  onChoose: (n: number) => void;
}) {
  const cells: { n: number; text: string; shown: Shown | null }[] = basis
    ? [{ n: 0, text: "As it was", shown: basis.view }, ...basis.view.fixes.slice(0, 9).map((f: Fix, i) => ({ n: i + 1, text: f.reason, shown: f.settings.bad ? null : f }))]
    : [];
  return (
    <div className="fixes" role="group" aria-label="Fixes">
      {!basis && <p className="detail">Computing fixes…</p>}
      {basis && !basis.view.fixes.length && <p className="detail">There is no ready fix for this trial.{basis.view.measurement.onset !== null && " You can drag an edge, or change a value beside the picture."}</p>}
      {basis && basis.view.fixes.length > 0 && cells.map(({ n, text, shown }) => (
        <button key={n} type="button" className={`fix${chosen === n - 1 ? " chosen" : ""}`} aria-pressed={chosen === n - 1} title={text} onClick={() => onChoose(n)}>
          {shown ? <Small trial={trial} shown={shown} settings={settings} /> : <span className="track none" />}
          <span className="text"><b>{n}</b> {text}</span>
        </button>
      ))}
    </div>
  );
}

function Values({ trial, own, measurement: m, onChange }: { trial: number; own: TrialSettings; measurement: Measurement | null; onChange: (next: TrialSettings) => void }) {
  const review = useTrials((s) => s.review);
  const { word } = infoOf(trial)!;
  const others = useMemo(() => {
    const words = new Map(store.get().session!.trials.map((t) => [t.trial, t.word]));
    const all = (review?.measurements ?? []).filter((x): x is Measurement => !!x && !x.bad && x.trial !== trial && words.get(x.trial) === word);
    const of = (f: (x: Measurement) => number | null) => median(all.flatMap((x) => f(x) ?? []));
    return { f1: of((x) => x.f1), f2: of((x) => x.f2), duration: of((x) => x.duration) };
  }, [review, trial, word]);
  const ms = (v: number | null | undefined) => fixed(v == null ? v : v * 1000, 0);
  const rows = [
    ["F1 (Hz)", fixed(m?.f1, 0), fixed(others.f1, 0)],
    ["F2 (Hz)", fixed(m?.f2, 0), fixed(others.f2, 0)],
    ["Duration (ms)", ms(m?.duration), ms(others.duration)],
  ] as const;
  const plain = analysisOf(own);
  const set = (key: "preemph" | "threshold" | "onset" | "offset") => (v: number | null) => {
    if (v === null) return;
    const next = { ...plain, [key]: v };
    if (key === "onset") next.offset ??= m?.offset ?? undefined;
    if (key === "offset") next.onset ??= m?.onset ?? undefined;
    if (next.onset !== undefined && next.offset !== undefined && next.offset - next.onset < LEAST) return;
    onChange(next);
  };
  const { duration } = infoOf(trial)!;
  return (
    <div className="measurements">
      <table className="values columns">
        <thead><tr><th scope="col"><span className="hidden">Value</span></th><th scope="col">This</th><th scope="col" title={`Median of the other trials of ${word}`}>Others</th></tr></thead>
        <tbody>
          {rows.map(([name, a, b]) => <tr key={name}><th scope="row">{name}</th><td>{a}</td><td>{b}</td></tr>)}
        </tbody>
      </table>
      {([
        ["Vowel onset", "onset", m?.onset ?? null, 3, "s", 0, duration], ["Vowel offset", "offset", m?.offset ?? null, 3, "s", 0, duration],
        ["Pre-emphasis", "preemph", m?.used.preemph ?? null, 2, "", -1, 2], ["Amplitude threshold", "threshold", m?.used.threshold ?? null, 4, "", 0, 1],
      ] as const).map(([label, key, value, digits, unit, min, max]) => (
        <div key={key} className="field">
          <label htmlFor={`own-${key}`}>{label}</label>
          <NumberInput id={`own-${key}`} value={value} digits={digits} min={min} max={max} onChange={set(key)} />
          <span className="unit">{unit}</span>
        </div>
      ))}
    </div>
  );
}

/** Trials with one cause and one remedy: all are drawn as they would become, then one decision settles them. */
function Together({ group, onClose }: { group: Group; onClose: () => void }) {
  const settings = useSettings();
  const remedy = group.remedy!;
  const [left, setLeft] = useState<ReadonlySet<number>>(new Set());
  // Those that the title is about first, then the others that change.
  const [trials] = useState(() => (remedy.kind === "trials" ? [...new Set([...group.trials.filter((t) => remedy.settings[t]), ...Object.keys(remedy.settings).map(Number)])] : group.trials));
  const [every, setEvery] = useState(trials.length <= SOME * 1.5);
  const drawn = every ? trials : trials.slice(0, SOME);
  const after = useMemo(() => applyRemedy(settings, remedy), [settings, remedy]);
  views.useVersion();
  useEffect(() => {
    wantPictures(drawn);
    wantViews(after, drawn);
    wantTracks(settings, []);
  }, [after, every]);
  const single = remedy.kind === "trials";
  const taken = trials.filter((t) => !left.has(t));
  const apply = () => {
    if (!taken.length) return;
    applyToGroup(single ? { ...remedy, settings: Object.fromEntries(taken.flatMap((t) => (remedy.settings[t] ? [[t, remedy.settings[t]]] : []))) } : remedy, taken, group.title);
    onClose();
    goOn();
  };
  const toggle = (t: number) => single && setLeft((old) => (old.has(t) ? new Set([...old].filter((x) => x !== t)) : new Set([...old, t])));
  useKeys({ Enter: apply, Escape: onClose, g: onClose });
  return (
    <main className="check">
      <div className="bar" role="toolbar" aria-label="One fix for all">
        <Button label={`Apply to ${taken.length} trials`} keys="Enter" primary disabled={!taken.length} onClick={apply} />
        <Button label="Cancel" keys="Escape" onClick={onClose} />
        <h2>{group.title}</h2>
      </div>
      <p className="reason">{remedy.reason}. {every ? "" : `The first ${SOME} are shown. `}The tracks are drawn as they become{single ? "; click a trial to leave it out" : ""}.</p>
      <div className="many">
        {drawn.map((t) => {
          const view = views.get(viewKey(after, t)) ?? null;
          return (
            <button key={t} type="button" className={`fix${left.has(t) ? "" : " chosen"}`} aria-pressed={!left.has(t)} disabled={!single} onClick={() => toggle(t)}>
              <Small trial={t} shown={view} settings={after} />
              <span className="text"><b>{t}</b> {infoOf(t)!.word}{left.has(t) ? ", left out" : view?.doubts[0] && !isNote(view.doubts[0]) ? `: ${view.doubts[0].reason}` : ""}</span>
            </button>
          );
        })}
        {!every && <Button label={`Show all ${trials.length}`} onClick={() => setEvery(true)} />}
      </div>
    </main>
  );
}
