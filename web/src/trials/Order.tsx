// One LPC order for each vowel: the same trials in rows, neighbouring orders in columns.
import { useEffect, useMemo, useRef, useState } from "react";
import { Canvas, useSize } from "../draw/canvas";
import { useTheme } from "../draw/theme";
import { fixed, percent } from "../format";
import { Button } from "../ui/controls";
import { pictureKey, spectrograms, trackKey, tracks, useBrightness, wantPictures, wantTracks } from "./data";
import type { Measurement, Settings, Tracks, Voice } from "./engine/types";
import { useKeys } from "./keys";
import { around, drawEdges, drawSound, drawTracks } from "./picture";
import { infoOf, play, setStep, setVoice, setVowel, showVowel, stop, store, useSettings, useTrials } from "./session";

/** Highest frequency in the pictures: F1 to F3 of adults; higher for children. */
export const topOf = (voice: Voice | null) => (voice === "child" ? 5500 : 4000);

/** `count` neighbouring orders around `middle`, inside those that were considered. */
export function columnsAround(all: readonly number[], middle: number, count: number): number[] {
  const at = Math.max(0, all.indexOf(middle));
  const from = Math.max(0, Math.min(at - Math.floor(count / 2), all.length - count));
  return all.slice(from, from + count);
}

function Example({ trial, tracks: t, order, measurement, settings }: { trial: number; tracks: Tracks | undefined; order: number; measurement: Measurement | null; settings: Settings }) {
  const theme = useTheme();
  const version = spectrograms.useVersion();
  const typical = useBrightness();
  const sound = useTrials((s) => s.sketches.get(trial)?.sound);
  const draw = useMemo(() => (g: CanvasRenderingContext2D, { width, height }: { width: number; height: number }) => {
    const data = spectrograms.get(pictureKey(trial));
    const { onset = null, offset = null } = measurement ?? {};
    const { duration } = infoOf(trial)!;
    const view = around(onset, offset, sound ?? { from: 0, to: duration }, duration, 0.05);
    const plot = { left: 0, width };
    const top = topOf(settings.voice);
    if (data && typical !== null) drawSound(g, data, typical, top, view, plot, height, theme);
    if (t) drawTracks(g, t, order, { onset, offset, top, small: true }, view, plot, height, theme);
    drawEdges(g, [onset, offset], view, plot, height, theme);
  }, [trial, t, order, measurement, sound, theme, version, typical, settings.voice]);
  return <Canvas draw={draw} />;
}

export function Order() {
  const session = useTrials((s) => s.session)!;
  const vowel = useTrials((s) => s.vowel)!;
  const suggestion = useTrials((s) => s.suggestions[vowel]);
  const accepted = useTrials((s) => s.history!.present.accepted);
  const review = useTrials((s) => s.review);
  const progress = useTrials((s) => s.progress);
  const settings = useSettings();
  tracks.useVersion();
  const box = useRef<HTMLDivElement>(null);
  const size = useSize(box);
  const info = session.vowels.find((v) => v.vowel === vowel)!;
  const inUse = settings.vowels[vowel]!.nlpc;
  // What would have been used without a choice, beside the others for contrast.
  const before = session.settings.vowels[vowel]!.nlpc;
  const fromFiles = useTrials((s) => s.ordersFromFiles);

  // Until somebody chooses, the recommended order is the one that Enter accepts; an accepted one stays chosen.
  const [chosen, setChosen] = useState<number | null>(null);
  useEffect(() => setChosen(null), [vowel, inUse, settings.voice]);
  const order = chosen ?? (accepted[vowel] ? inUse : suggestion?.nlpc ?? inUse);

  const all = useMemo(() => suggestion?.candidates.map((c) => c.nlpc) ?? [], [suggestion]);
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const room = Math.min(all.length, Math.max(1, Math.min(6, Math.floor((size?.width ?? 0) / (rem * 8)))));
  const count = room > 5 ? 5 : room;
  const [middle, setMiddle] = useState<number | null>(null);
  useEffect(() => setMiddle(null), [vowel]);
  let columns = columnsAround(all, middle ?? order, count);
  // The columns stay where they are while the choice moves among them.
  if (all.includes(order) && !columns.includes(order)) columns = columnsAround(all, order, count);
  const middleNow = columns[Math.floor(columns.length / 2)] ?? null;
  if (!columns.includes(before) && all.includes(before) && count > 1) columns = [...columns.slice(0, room - 1), before].sort((a, b) => a - b);
  const choose = (by: number) => {
    const next = all[all.indexOf(order) + by];
    if (next === undefined) return;
    setMiddle(middleNow);
    setChosen(next);
  };

  const rows = suggestion?.examples ?? [];
  const [row, setRow] = useState(0);
  useEffect(() => setRow(0), [vowel]);
  useEffect(() => {
    if (!rows.length) return;
    wantPictures(rows);
    wantTracks(settings, rows.map((trial) => ({ trial, orders: all })));
  }, [rows, settings, all]);
  const measured = useMemo(() => new Map(review?.measurements.flatMap((m) => (m ? [[m.trial, m] as const] : []))), [review]);

  const accept = () => {
    if (!suggestion) return;
    stop();
    const note = order === suggestion.nlpc ? `Recommended: ${suggestion.reason}` : `Order ${suggestion.nlpc} was recommended: ${suggestion.reason}`;
    setVowel(vowel, { nlpc: order }, note);
    const next = session.vowels.find((v) => !store.get().history!.present.accepted[v.vowel]);
    if (next) showVowel(next.vowel);
    else setStep("check");
  };
  const listen = () => (store.get().playing ? stop() : rows[row] !== undefined && void play(rows[row]!));
  useKeys({
    ArrowLeft: () => choose(-1), ArrowRight: () => choose(1), ArrowUp: () => setRow(Math.max(0, row - 1)), ArrowDown: () => setRow(Math.min(rows.length - 1, row + 1)),
    Enter: accept, " ": listen,
  });

  const least = info.trials.length;
  return (
    <main className="order">
      <div className="bar" role="toolbar" aria-label="LPC order">
        <Button label={`Accept order ${order}`} name={`Accept LPC order ${order} for ${vowel}`} keys="Enter" primary disabled={!suggestion} onClick={accept} />
        <h2>LPC order for {vowel}</h2>
        <span className="detail words">{info.words.join(", ")}; {info.trials.length} trials</span>
        <span className="space" />
        <label className="voice">Voice{" "}
          <select value={settings.voice ?? ""} onChange={(e) => setVoice((e.target.value || null) as Voice | null)}>
            {settings.voice === null && <option value="">Not given</option>}
            <option value="female">Female</option>
            <option value="male">Male</option>
            <option value="child">Child</option>
          </select>
        </label>
      </div>
      <p className="reason">
        {suggestion
          ? <>Recommended: <b>{suggestion.nlpc}</b>. {suggestion.reason}{suggestion.basedOn < least && progress.analysed < progress.total ? ` So far from ${suggestion.basedOn} of ${least} trials.` : ""}</>
          : "Analysing the first trials…"}
      </p>
      <div ref={box} className="orders" style={{ gridTemplateColumns: `minmax(3.2rem, auto) repeat(${Math.max(1, columns.length)}, minmax(0, 1fr))`, gridTemplateRows: `auto repeat(${Math.max(1, rows.length)}, minmax(3.4rem, 1fr))` }}>
        <span />
        {columns.map((n) => {
          const c = suggestion!.candidates.find((c) => c.nlpc === n)!;
          return (
            <button key={n} type="button" className={`column${n === order ? " chosen" : ""}`} aria-pressed={n === order} onClick={() => setChosen(n)}>
              <span><b>{n}</b>{" "}{[n === suggestion!.nlpc && "recommended", n === inUse && accepted[vowel] && "accepted", n === before && (fromFiles ? "in the files" : "wave_viewer’s default")].filter(Boolean).join(", ")}</span>
              <span className="detail">F1 {fixed(c.f1, 0)} F2 {fixed(c.f2, 0)} Hz; breaks in {percent(c.jumps, 0)} %</span>
            </button>
          );
        })}
        {rows.map((trial, r) => {
          const t = tracks.get(trackKey(settings, trial, all));
          return [
            <button key={trial} type="button" className={`row-name${r === row ? " now" : ""}`} aria-label={`Play trial ${trial}, ${infoOf(trial)!.word}`} onClick={() => { setRow(r); void play(trial); }}>
              <span>{trial}</span><span>{infoOf(trial)!.word}</span>
            </button>,
            ...columns.map((n) => (
              <div key={`${trial}/${n}`} className={`example${n === order ? " chosen" : ""}${r === rows.length - 1 ? " last" : ""}`} onClick={() => setChosen(n)}>
                <Example trial={trial} tracks={t} order={n} measurement={measured.get(trial) ?? null} settings={settings} />
              </div>
            )),
          ];
        })}
      </div>
    </main>
  );
}
