// The vowel plane beside a trial.
import { useMemo, useState } from "react";
import type { Measurement } from "./engine/types";
import { Scatter, type Spot, outline } from "./Scatter";
import { goTo, infoOf, openTrials, store, useSettings, useTrials } from "./session";

export function useSpots(vowel: string | null): Spot[] {
  const review = useTrials((s) => s.review);
  const session = useTrials((s) => s.session)!;
  const settings = useSettings();
  return useMemo(() => {
    const open = new Set(openTrials(store.get()));
    const vowels = new Map(session.trials.map((t) => [t.trial, t.vowel]));
    return (review?.measurements ?? []).flatMap((m): Spot[] =>
      m && !m.bad && !settings.trials[m.trial]?.bad && m.f1 !== null && m.f2 !== null && (vowel === null || vowels.get(m.trial) === vowel)
        ? [{ trial: m.trial, x: m.f2, y: m.f1, shape: open.has(m.trial) ? "ring" : "dot", tone: 1 }]
        : []);
  }, [review, session, settings, vowel]);
}

export const F1 = { label: "F1 (Hz)", reverse: true, least: 200 };
export const F2 = { label: "F2 (Hz)", reverse: true, least: 400 };

export function Plane({ vowel, trial, measurement: m }: { vowel: string; trial: number; measurement: Measurement | null }) {
  const spots = useSpots(vowel);
  const [over, setOver] = useState<number | null>(null);
  const others = useMemo(() => spots.filter((s) => s.trial !== trial), [spots, trial]);
  return (
    <section className="plane">
      <h2>{vowel}: {spots.length} trials</h2>
      <Scatter
        name={`Vowel plane of ${vowel}`} spots={others} x={F2} y={F1} current={m && m.f1 !== null && m.f2 !== null ? { x: m.f2, y: m.f1 } : null}
        onPick={goTo} onHover={setOver}
      />
      <p className="detail legend">{over !== null ? `${over} ${infoOf(over)!.word}` : <><Key shape="dot" /> no doubt or settled <Key shape="ring" /> to check</>}</p>
    </section>
  );
}

export function Key({ shape, tone = 1 }: { shape: Spot["shape"]; tone?: Spot["tone"] }) {
  return <svg className="key" viewBox="0 0 12 12" aria-hidden="true"><path className={`mark ${shape} tone${tone}`} d={outlineAt(shape)} /></svg>;
}
const outlineAt = (shape: Spot["shape"]) => outline[shape](6, 6, 3.6);
