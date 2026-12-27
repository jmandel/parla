import type { ReactNode } from "react";
import { useCallback, useMemo } from "react";
import { edit, finishGesture, selectAndShow } from "../actions";
import { asksForMale, ceilingOf, withSpeaker } from "../doc/doc";
import { type Draw, Canvas } from "../draw/canvas";
import { setFont } from "../draw/tracks";
import { useTheme } from "../draw/theme";
import type { LtasData, MeasuredQuantity, PitchData, PitchUnit } from "../engine/types";
import { UNITS, count, fixed, percent } from "../format";
import { store, useApp, useDoc } from "../store";
import { ticks } from "../view/timeline";
import { Field, NumberInput } from "./controls";
import { Icon } from "./icons";
import { SpeakerSelect } from "./Settings";

export function PitchUnitSelect({ id }: { id?: string }) {
  const unit = useApp((s) => s.unit);
  return (
    <select id={id} aria-label={id ? undefined : "Pitch unit"} value={unit} onChange={(e) => store.set({ unit: e.target.value as PitchUnit })}>
      {UNITS.map((u) => (
        <option key={u.id} value={u.id}>{u.label}</option>
      ))}
    </select>
  );
}

/** Digital silence has an intensity of −300 dB in Praat; that is no measurement. */
const audible = (db: number | null) => (db !== null && db < -100 ? null : db);
const scaled = (v: number | null | undefined, factor: number) => (v === null || v === undefined ? null : v * factor);

function Row({ label, value, unit, pending }: { label: string; value: string; unit?: string; pending?: boolean }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      {pending ? <td className="pending"><span aria-hidden="true">…</span><span className="hidden">being computed</span></td> : <td>{value}</td>}
      <td className="unit">{unit}</td>
    </tr>
  );
}

function Group({ label, extra, problem, children }: { label: string; extra?: ReactNode; problem?: string; children: ReactNode }) {
  return (
    <section>
      <div className="heading">
        <h3>{label}</h3>
        {extra}
      </div>
      {problem ? <p className="problem">{problem}</p> : children}
    </section>
  );
}

function Spectrum({ data, label }: { data: LtasData; label: string }) {
  const theme = useTheme();
  const shape = useMemo(() => {
    let max = -Infinity;
    for (const v of data.db) if (v > max) max = v;
    return { hi: Math.ceil(max / 10) * 10, lo: Math.ceil(max / 10) * 10 - 80 };
  }, [data]);
  const draw = useCallback<Draw>(
    (g, { width, height }) => {
      const { axis, db } = data;
      const font = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.7;
      const bottom = height - font * 1.6;
      const y = (v: number) => Math.min(bottom, ((shape.hi - v) / (shape.hi - shape.lo)) * bottom);
      setFont(g, font);
      const t = ticks(0, axis.xmax, (axis.xmax * font * 4) / width);
      g.textBaseline = "alphabetic";
      for (const v of t.values) {
        const x = (v / axis.xmax) * width;
        g.fillStyle = theme.line;
        g.fillRect(Math.min(x, width - 1), 0, 1, bottom);
        const text = v === t.values.at(-1) ? `${v / 1000} kHz` : String(v / 1000);
        const w = g.measureText(text).width;
        g.fillStyle = theme.muted;
        g.fillText(text, Math.min(Math.max(0, x - w / 2), width - w), height - 2);
      }
      // One vertical stroke per pixel column from the weakest to the strongest component.
      g.beginPath();
      const perPixel = axis.xmax / width;
      if (perPixel > axis.dx) {
        for (let px = 0; px < width; px++) {
          let [lo, hi] = [Infinity, -Infinity];
          const to = Math.min(axis.nx, Math.ceil(((px + 1) * perPixel - axis.x1) / axis.dx) + 1);
          for (let i = Math.max(0, Math.floor((px * perPixel - axis.x1) / axis.dx)); i < to; i++) {
            lo = Math.min(lo, db[i]!);
            hi = Math.max(hi, db[i]!);
          }
          if (lo > hi) continue;
          g.moveTo(px + 0.5, y(hi) - 0.5);
          g.lineTo(px + 0.5, y(lo) + 0.5);
        }
      } else for (let i = 0; i < axis.nx; i++) g.lineTo((axis.x1 + i * axis.dx) / perPixel, y(db[i]!));
      g.strokeStyle = theme.wave;
      g.lineWidth = 1;
      g.stroke();
      g.fillStyle = theme.line;
      g.fillRect(0, bottom, width, 1);
    },
    [data, shape, theme],
  );
  return (
    <div role="img" aria-label={`${label}, 0 to the highest frequency, 80 dB range`}>
      <Canvas draw={draw} className="spectrum" />
    </div>
  );
}

function SpectrumGroup({ cursor }: { cursor: boolean }) {
  const open = useApp((s) => s.spectrumOpen);
  const average = useApp((s) => s.average);
  const spectrum = useApp((s) => s.spectrum);
  const ltas = useApp((s) => s.ltas);
  const { ltasBandwidth } = useDoc();
  const m = spectrum.value?.moments;
  const { value, error } = average ? ltas : spectrum;
  return (
    <details
      className="group"
      open={open}
      onToggle={(e) => store.set({ spectrumOpen: e.currentTarget.open })}
    >
      <summary>Spectrum</summary>
      <Field label="Type">
        {(id) => (
          <select id={id} value={average ? "average" : "spectrum"} onChange={(e) => store.set({ average: e.target.value === "average" })}>
            <option value="spectrum">Spectrum</option>
            <option value="average">Long-term average</option>
          </select>
        )}
      </Field>
      {average && (
        <Field label="Bandwidth" unit="Hz">
          {(id) => (
            <NumberInput id={id} value={ltasBandwidth} positive onDone={finishGesture}
              onChange={(v) => edit((d) => ({ ...d, ltasBandwidth: v! }), "ltasBandwidth")} />
          )}
        </Field>
      )}
      {cursor && <p className="problem">Select a part to see its spectrum.</p>}
      {error && <p className="problem">{error}</p>}
      {value && !cursor && <Spectrum data={value} label={average ? "Long-term average spectrum" : "Spectrum"} />}
      {!average && spectrum.value && !cursor && (
        <table className="values">
          <tbody>
            <Row label="Centre of gravity" value={fixed(m?.centreOfGravity, 0)} unit="Hz" />
            <Row label="Standard deviation" value={fixed(m?.standardDeviation, 0)} unit="Hz" />
            <Row label="Skewness" value={fixed(m?.skewness, 3)} />
            <Row label="Kurtosis" value={fixed(m?.kurtosis, 3)} />
          </tbody>
        </table>
      )}
    </details>
  );
}

/** The measured range in one line; every number can be typed. */
export function TimeRange() {
  const selection = useApp((s) => s.selection);
  const duration = useApp((s) => s.view.duration);
  const { from, to } = selection ?? { from: 0, to: duration };
  const number = (label: string, value: number, min: number, max: number, set: (v: number) => void) => (
    <NumberInput label={label} value={value} digits={4} min={min} max={max} onChange={(v) => set(v!)} />
  );
  if (selection && from === to) {
    return (
      <section>
        <h2>Cursor</h2>
        <div className="range">
          <span>{number("Time", from, 0, duration, (v) => selectAndShow({ from: v, to: v }, v))} s</span>
        </div>
      </section>
    );
  }
  return (
    <section>
      <h2>{selection ? "Selection" : "Whole recording"}</h2>
      <div className="range">
        <span>
          {number("Start", from, 0, to, (v) => selectAndShow({ from: v, to }, v))} –{" "}
          {number("End", to, from, duration, (v) => selectAndShow({ from, to: v }, v))} s
        </span>
        <span>
          <span className="word">Duration </span>
          {number("Duration", to - from, 0, duration - from, (v) => selectAndShow({ from, to: from + v }, from + v))} s
        </span>
      </div>
    </section>
  );
}

/** From this share of voiceless frames on, the formants are partly those of noise. */
const VOICELESS = 0.2;

/** The share of frames without pitch in the measured range; null when it has no frames. */
function voiceless(pitch: PitchData, { from, to }: { from: number; to: number }): number | null {
  const { x1, dx, nx } = pitch.axis;
  let [count, without] = [0, 0];
  for (let i = Math.max(0, Math.ceil((from - x1) / dx)); i < nx && x1 + i * dx <= to; i++) {
    count++;
    if (Number.isNaN(pitch.hz[i]!)) without++;
  }
  return count ? without / count : null;
}

/** What to know before trusting the formants: noise in the range, and a ceiling that hardly fits the voice. */
function FormantNotes({ from, to }: { from: number; to: number }) {
  const doc = useDoc();
  const pitch = useApp((s) => s.pitch.value);
  const medianPitch = useApp((s) => s.medianPitch);
  const share = useMemo(() => (pitch && from < to ? voiceless(pitch, { from, to }) : null), [pitch, from, to]);
  return (
    <>
      {share !== null && share > VOICELESS && (
        <p className="hint">{share > 0.95 ? "Voiceless" : share > 0.5 ? "Mostly voiceless" : "Partly voiceless"}: select a vowel for its formants.</p>
      )}
      {asksForMale(doc, medianPitch) && (
        <div className="suggestion">
          <button type="button" className="link" onClick={() => edit((d) => withSpeaker(d, "male"))}>
            Low voice. Ceiling for men, {ceilingOf("male")} Hz?
          </button>
          <button type="button" className="button bare" aria-label={`Keep ${ceilingOf("female")} Hz`} title={`Keep ${ceilingOf("female")} Hz`} onClick={() => edit((d) => withSpeaker(d, "female"))}>
            <Icon name="close" />
          </button>
        </div>
      )}
    </>
  );
}

export function MeasurementPanel() {
  const doc = useDoc();
  const { value: m, error, pending } = useApp((s) => s.measurements);
  const unit = useApp((s) => s.unit);
  const { short, digits } = UNITS.find((u) => u.id === unit)!;
  const cursor = useApp((s) => s.selection !== null && s.selection.from === s.selection.to);
  const problem = (q: MeasuredQuantity) => m?.problems[q];
  // During a drag, the values of the last measured range stay, but not as if they were those of the new one.
  const outdated = useApp((s) => {
    const r = s.measurements.value;
    const { from, to } = s.selection ?? { from: 0, to: s.view.duration };
    return !!r && (Math.abs(r.from - from) > 1e-9 || Math.abs(r.to - to) > 1e-9);
  });
  const waiting = (q: MeasuredQuantity) => m?.pending.includes(q);
  const pitch = m?.pitch[unit];
  const v = m?.voice;
  const busy = waiting("voice");
  const more = useApp((s) => s.moreVoice);
  return (
    <div className={`measurements${outdated ? " outdated" : ""}`} aria-busy={pending || outdated}>
      <TimeRange />
      {error && <p className="problem" role="alert">{error}</p>}
      {!m && pending && <p className="measuring" role="status">Measuring…</p>}
      {m && (
        <>
          <Group
            label="Pitch"
            problem={problem("pitch")}
            extra={<PitchUnitSelect />}
          >
            <table className="values">
              <tbody>
                {cursor ? (
                  <Row label="Pitch" value={fixed(pitch?.mean, digits)} unit={short} />
                ) : (
                  <>
                    <Row label="Mean" value={fixed(pitch?.mean, digits)} unit={short} />
                    <Row label="Median" value={fixed(pitch?.median, digits)} unit={short} />
                    <Row label="Standard deviation" value={fixed(pitch?.standardDeviation, digits)} unit={short} />
                    <Row label="Minimum" value={fixed(pitch?.minimum, digits)} unit={short} />
                    <Row label="Maximum" value={fixed(pitch?.maximum, digits)} unit={short} />
                  </>
                )}
              </tbody>
            </table>
          </Group>
          <Group label="Formants" problem={problem("formants")} extra={<SpeakerSelect doc={doc} />}>
            <FormantNotes from={m.from} to={m.to} />
            <table className="values columns">
              <thead>
                <tr>
                  <th scope="col">Hz</th>
                  <th scope="col">{cursor ? "Frequency" : "Median"}</th>
                  {!cursor && <th scope="col">Mean</th>}
                  {!cursor && <th scope="col">SD</th>}
                  <th scope="col"><abbr title={cursor ? "Bandwidth" : "Bandwidth (median)"}>BW</abbr></th>
                </tr>
              </thead>
              <tbody>
                {m.formants.map((f, i) => (
                  <tr key={i}>
                    <th scope="row">F{i + 1}</th>
                    <td>{fixed(cursor ? f.frequency : f.median, 0)}</td>
                    {!cursor && <td>{fixed(f.frequency, 0)}</td>}
                    {!cursor && <td>{fixed(f.standardDeviation, 0)}</td>}
                    <td>{fixed(f.bandwidth, 0)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Group>
          {!cursor && (
            <Group label="Voice quality" problem={problem("voice")}>
              <table className="values">
                <tbody>
                  <Row label="HNR, voiced parts" value={fixed(v?.meanHnrDb, 2)} unit="dB" pending={busy} />
                  <Row label="Jitter (local)" value={percent(v?.jitterLocal, 3)} unit="%" pending={busy} />
                  <Row label="Shimmer (local)" value={percent(v?.shimmerLocal, 3)} unit="%" pending={busy} />
                  <Row label="CPPS" value={fixed(m.cpps, 2)} unit="dB" pending={waiting("cpps")} />
                  <Row label="Voice breaks" value={count(v?.voiceBreaks)} pending={busy} />
                  <Row label="Unvoiced frames" value={percent(v?.unvoicedFraction)} unit="%" pending={busy} />
                  <tr>
                    <th scope="row" colSpan={3}>
                      <button type="button" className="more" aria-expanded={more} onClick={() => store.set({ moreVoice: !more })}>
                        {more ? "Less" : "More"}
                      </button>
                    </th>
                  </tr>
                  {more && (
                    <>
                      <Row label="Jitter (local, absolute)" value={fixed(scaled(v?.jitterLocalAbsolute, 1e6), 1)} unit="µs" pending={busy} />
                      <Row label="Jitter (rap)" value={percent(v?.jitterRap, 3)} unit="%" pending={busy} />
                      <Row label="Jitter (ppq5)" value={percent(v?.jitterPpq5, 3)} unit="%" pending={busy} />
                      <Row label="Jitter (ddp)" value={percent(v?.jitterDdp, 3)} unit="%" pending={busy} />
                      <Row label="Shimmer (local, dB)" value={fixed(v?.shimmerLocalDb, 3)} unit="dB" pending={busy} />
                      <Row label="Shimmer (apq3)" value={percent(v?.shimmerApq3, 3)} unit="%" pending={busy} />
                      <Row label="Shimmer (apq5)" value={percent(v?.shimmerApq5, 3)} unit="%" pending={busy} />
                      <Row label="Shimmer (apq11)" value={percent(v?.shimmerApq11, 3)} unit="%" pending={busy} />
                      <Row label="Shimmer (dda)" value={percent(v?.shimmerDda, 3)} unit="%" pending={busy} />
                      <Row label="H1−H2, points" value={fixed(v?.h1MinusH2Points, 2)} unit="dB" pending={busy} />
                      <Row label="H1−H2, curve" value={fixed(v?.h1MinusH2Curve, 2)} unit="dB" pending={busy} />
                      <Row label="NHR" value={fixed(v?.meanNhr, 4)} pending={busy} />
                      <Row label={"Auto\u00ADcorrelation"} value={fixed(v?.meanAutocorrelation, 4)} pending={busy} />
                      <Row label="Degree of voice breaks" value={percent(v?.voiceBreakFraction)} unit="%" pending={busy} />
                      <Row label="Pulses" value={count(v?.pulses)} pending={busy} />
                      <Row label="Periods" value={count(v?.periods)} pending={busy} />
                      <Row label="Mean period" value={fixed(scaled(v?.meanPeriod, 1000), 3)} unit="ms" pending={busy} />
                      <Row label="SD of period" value={fixed(scaled(v?.sdPeriod, 1000), 3)} unit="ms" pending={busy} />
                    </>
                  )}
                </tbody>
              </table>
              {problem("cpps") && <p className="problem">{problem("cpps")}</p>}
            </Group>
          )}
          <Group label="Intensity" problem={problem("intensity")}>
            <table className="values">
              <tbody>
                {cursor ? (
                  <Row label="Intensity" value={fixed(audible(m.intensity.mean), 2)} unit="dB" />
                ) : (
                  <>
                    <Row label="Mean" value={fixed(audible(m.intensity.mean), 2)} unit="dB" />
                    <Row label="Minimum" value={fixed(audible(m.intensity.minimum), 2)} unit="dB" />
                    <Row label="Maximum" value={fixed(audible(m.intensity.maximum), 2)} unit="dB" />
                  </>
                )}
              </tbody>
            </table>
          </Group>
          <Group label="Harmonicity" problem={problem("harmonicity")}>
            <table className="values">
              <tbody>
                <Row label={cursor ? "Harmonicity" : "Mean, without silence"} value={fixed(m.harmonicity, 2)} unit="dB" pending={waiting("harmonicity")} />
              </tbody>
            </table>
          </Group>
        </>
      )}
      <SpectrumGroup cursor={cursor} />
    </div>
  );
}
