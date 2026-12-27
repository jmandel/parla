// All trials at once: in the vowel plane and along the session. Conditions only on demand.
import { useEffect, useMemo, useState } from "react";
import { fixed } from "../format";
import { Button } from "../ui/controls";
import type { Conditions } from "./engine/types";
import { useKeys } from "./keys";
import { phasesOf, runningMedian } from "./model";
import { F1, F2, Key, useSpots } from "./Plane";
import { Provisional } from "./Provisional";
import { Scatter, type Spot } from "./Scatter";
import { goTo, infoOf, markBad, setFilter, setStep, showConditions, useTrials } from "./session";

/** Told apart by shape first and lightness second. */
const LOOKS: Pick<Spot, "shape" | "tone">[] = [
  { shape: "dot", tone: 0 }, { shape: "triangle", tone: 2 }, { shape: "square", tone: 1 }, { shape: "diamond", tone: 0 }, { shape: "cross", tone: 1 }, { shape: "ring", tone: 0 },
];

function useLooks(conditions: Conditions | null): Map<string, Pick<Spot, "shape" | "tone">> {
  return useMemo(() => new Map([...new Set(conditions?.condition)].map((c, i) => [c, LOOKS[i % LOOKS.length]!])), [conditions]);
}

/** Trials in the running median. */
const WIDTH = 11;

/** One formant along the session, for one vowel. Once conditions are shown: phases as spans, and a running median. */
function Along({ formant, vowel, spots, conditions, looks, plot }: {
  formant: "F1" | "F2";
  /** null: all vowels together. */
  vowel: string | null;
  spots: Spot[];
  conditions: Conditions | null;
  looks: ReturnType<typeof useLooks>;
  plot: Omit<Parameters<typeof Scatter>[0], "name" | "spots" | "x" | "y">;
}) {
  const session = useTrials((s) => s.session)!;
  const points = useMemo(() => {
    const inside = vowel === null ? null : new Set(session.vowels.find((v) => v.vowel === vowel)!.trials);
    return spots.filter((s) => !inside || inside.has(s.trial)).map((s) => ({ ...s, x: s.trial, y: formant === "F1" ? s.y : s.x }));
  }, [spots, vowel, formant, session]);
  const phases = useMemo(() => conditions && phasesOf(session.trials.map((t) => t.trial), conditions.condition), [conditions, session]);
  // In a design with phases one line; where conditions are mixed, one for each.
  const lines = useMemo(() => {
    if (!conditions) return [];
    if (phases) return [{ name: "", points: runningMedian(points, WIDTH) }];
    const of = new Map(session.trials.map((t, i) => [t.trial, conditions.condition[i]!]));
    return [...looks.keys()].map((name) => ({ name, points: runningMedian(points.filter((p) => of.get(p.trial) === name), WIDTH) }));
  }, [conditions, phases, points, looks, session]);
  const shown = useMemo(() => (phases ? points.map((p) => ({ ...p, shape: "dot" as const, tone: 2 as const })) : points), [phases, points]);
  const [first, last] = [session.trials[0]?.trial ?? 1, session.trials.at(-1)?.trial ?? 1];
  return (
    <Scatter
      name={`${formant}${vowel ? ` of ${vowel}` : ""} along the session`} spots={shown} {...plot}
      x={{ label: "Trial", least: last - first, whole: true }} y={{ label: `${formant} (Hz)${vowel ? `, ${vowel}` : ""}`, least: formant === "F1" ? 150 : 300 }}
      behind={(at, area) => phases?.map((p, i) => {
        const [a] = at({ x: p.from - 0.5, y: 0 });
        const [b] = at({ x: p.to + 0.5, y: 0 });
        return (
          <g key={p.from} className={`phase${i % 2 ? " odd" : ""}`}>
            <rect x={a} y={area.top} width={Math.max(0, b - a)} height={area.height} />
            <text x={(a + b) / 2} y={area.top + area.height - 6} textAnchor="middle">{p.name}</text>
          </g>
        );
      })}
    >
      {(at) => lines.map(({ name, points }, i) => points.length > 1 && (
        <g key={name} className={`median line${i}`}>
          <polyline className="halo" points={points.map((p) => at(p).map((v) => v.toFixed(1)).join()).join(" ")} />
          <polyline points={points.map((p) => at(p).map((v) => v.toFixed(1)).join()).join(" ")} />
        </g>
      ))}
    </Scatter>
  );
}

export function Overview() {
  const session = useTrials((s) => s.session)!;
  const review = useTrials((s) => s.review);
  const conditions = useTrials((s) => s.conditions);
  const [vowel, setVowel] = useState<string | null>(session.vowels.length === 1 ? session.vowels[0]!.vowel : null);
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [over, setOver] = useState<number | null>(null);
  const [asking, setAsking] = useState(false);
  const looks = useLooks(conditions);
  const plain = useSpots(vowel);
  const spots = useMemo(() => {
    if (!conditions) return plain;
    const of = new Map(session.trials.map((t, i) => [t.trial, conditions.condition[i]!]));
    return plain.map((s) => ({ ...s, ...looks.get(of.get(s.trial)!) }));
  }, [plain, conditions, looks, session]);
  useEffect(() => setSelected(new Set()), [vowel]);

  const chosen = [...selected].sort((a, b) => a - b);
  const pick = (t: number) => setSelected((old) => (old.has(t) ? new Set([...old].filter((x) => x !== t)) : new Set([...old, t])));
  const check = () => {
    if (chosen.length) setFilter({ by: "chosen", trials: chosen });
  };
  const bad = () => {
    markBad(chosen, true);
    setSelected(new Set());
  };
  useKeys({ Enter: () => (chosen.length ? check() : setStep("save")), b: bad, Escape: () => setSelected(new Set()) });

  // Where to name the vowels in the plane: above most of their trials.
  const middles = useMemo(() => session.vowels.flatMap((v) => {
    const inside = new Set(v.trials);
    const own = spots.filter((s) => inside.has(s.trial));
    const at = (f: (s: Spot) => number, share: number) => own.map(f).sort((a, b) => a - b)[Math.floor(own.length * share)]!;
    return own.length ? [{ vowel: v.vowel, x: at((s) => s.x, 0.5), y: at((s) => s.y, 0.04) }] : [];
  }), [spots, session]);
  const m = over === null ? null : review?.measurements.find((m) => m?.trial === over);
  const plot = { selected, onPick: pick, onHover: setOver, onLasso: (t: number[]) => setSelected(new Set(t)) };
  const single = vowel ?? (session.vowels.length === 1 ? session.vowels[0]!.vowel : null);
  const rows: { formant: "F1" | "F2"; vowel: string }[] = single
    ? [{ formant: "F1", vowel: single }, { formant: "F2", vowel: single }]
    : session.vowels.map((v) => ({ formant: "F1", vowel: v.vowel }));

  return (
    <main className="overview-step">
      <div className="bar" role="toolbar" aria-label="Overview">
        <Button label={chosen.length ? `Check ${chosen.length} selected` : "Check selected"} keys="Enter" primary disabled={!chosen.length} onClick={check} />
        <Button label="Mark as bad" keys="B" disabled={!chosen.length} onClick={bad} />
        <label>Vowel{" "}
          <select value={vowel ?? ""} onChange={(e) => setVowel(e.target.value || null)}>
            {session.vowels.length > 1 && <option value="">All</option>}
            {session.vowels.map((v) => <option key={v.vowel} value={v.vowel}>{v.vowel} ({v.words.join(", ")})</option>)}
          </select>
        </label>
        <p className="status" role="status">
          {m ? <><button type="button" className="link" onClick={() => goTo(m.trial)}>{m.trial} {infoOf(m.trial)!.word}</button> F1 {fixed(m.f1, 0)}, F2 {fixed(m.f2, 0)} Hz</>
            : <span className="detail">Click a trial or draw a loop around several.</span>}
        </p>
        {!conditions && <Button label="Show conditions" onClick={() => setAsking(true)} />}
        {!chosen.length && <Button label="Save" keys="Enter" onClick={() => setStep("save")} />}
      </div>
      {asking && !conditions && (
        <div className="message" role="alertdialog" aria-label="Show conditions">
          <span className="text">You will no longer be blind to the conditions of this session. That is recorded and cannot be undone.</span>
          <Button label="Show conditions" primary onClick={() => void showConditions()} />
          <Button label="Stay blind" onClick={() => setAsking(false)} />
        </div>
      )}
      <Provisional />
      <p className="legend">
        {conditions ? [...looks].map(([c, look]) => <span key={c}><Key shape={look.shape} tone={look.tone} /> {c}</span>)
          : <><span><Key shape="dot" /> no doubt or settled</span><span><Key shape="ring" /> to check</span></>}
        <span className="detail">{spots.length} trials; bad ones are left out{conditions ? `. Line: median of ${WIDTH} trials` : ""}</span>
      </p>
      <div className="plots">
        <Scatter name="Vowel plane" spots={spots} x={F2} y={F1} {...plot}>
          {(at) => !vowel && middles.map((v) => {
            const [x, y] = at(v);
            return <text key={v.vowel} className="vowel" x={x} y={Math.max(20, y - 9)} textAnchor="middle">{v.vowel}</text>;
          })}
        </Scatter>
        <div className="along">
          {rows.map((r) => <Along key={`${r.formant}/${r.vowel}`} {...r} spots={spots} conditions={conditions} looks={looks} plot={plot} />)}
        </div>
      </div>
    </main>
  );
}
