import type { ReactNode } from "react";
import { useCallback, useMemo, useState } from "react";
import { edit, finishGesture, play, selectAndShow, stopPlaying } from "../actions";
import { GNE_AT_ONCE, rangeKey } from "../analyses";
import { type Doc, asksForMale, ceilingOf, withCeilingChoice, withSpeaker, withoutCeilingChoices } from "../doc/doc";
import { type Draw, Canvas } from "../draw/canvas";
import { haloed, setFont } from "../draw/tracks";
import { useTheme } from "../draw/theme";
import { engine } from "../engine-instance";
import type { FormantData, LtasData, MeasuredQuantity, Measurements, PitchData, PitchUnit, VocalTract } from "../engine/types";
import { UNITS, count, fixed, percent } from "../format";
import { store, useApp, useDoc } from "../store";
import { ticks } from "../view/timeline";
import { analyseChannel } from "../sound/change";
import { CorrectPitch, CorrectPulses } from "./Correct";
import { Button, Field, NumberInput } from "./controls";
import { saveSource } from "./exports";
import { Icon } from "./icons";
import { AudapterControls, AudapterSwitch } from "./Audapter";
import { BandInput, SpeakerSelect } from "./Settings";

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

/** Mean power up to a frequency, in dB. */
function meanPower({ axis, db }: LtasData, to: number): number {
  let [sum, n] = [0, 0];
  for (; n < axis.nx && axis.x1 + n * axis.dx <= to; n++) sum += 10 ** (db[n]! / 10);
  return 10 * Math.log10(sum / n);
}

interface SpectrumProps {
  data: LtasData;
  /** Drawn over the spectrum with the same mean power; its own level depends on the frame alone. */
  prediction?: VocalTract;
  /** A trend line, at its own level. */
  line?: LtasData | null;
  /** The axis counts harmonics. */
  harmonics?: boolean;
  /** A click gives its frequency. */
  pick?: (hz: number) => void;
  label: string;
}
function Spectrum({ data, prediction, line, harmonics, pick, label }: SpectrumProps) {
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
        const text = harmonics ? String(v) : v === t.values.at(-1) ? `${v / 1000} kHz` : String(v / 1000);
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
      if (line) {
        const trend = new Path2D();
        line.db.forEach((v, i) => trend.lineTo(((line.axis.x1 + i * line.axis.dx) / axis.xmax) * width, y(v)));
        haloed(g, trend, theme.formant, theme.halo, 1.5);
      }
      if (!prediction) return;
      const { spectrum, formants } = prediction;
      const x = (hz: number) => (hz / axis.xmax) * width;
      g.font = `600 ${g.font}`;
      let free = 0;
      formants.forEach(({ frequency }, i) => {
        if (frequency > axis.xmax) return;
        g.fillStyle = theme.formant;
        g.fillRect(x(frequency) - 0.5, font * 1.2, 1, bottom - font * 1.2);
        const text = `F${i + 1}`;
        const w = g.measureText(text).width;
        const left = Math.min(Math.max(free, x(frequency) - w / 2), width - w);
        g.fillText(text, left, font);
        free = left + w + font * 0.3;
      });
      if (spectrum === data) return;
      const raise = meanPower(data, spectrum.axis.xmax) - meanPower(spectrum, axis.xmax);
      const curve = new Path2D();
      spectrum.db.forEach((v, i) => curve.lineTo(x(spectrum.axis.x1 + i * spectrum.axis.dx), y(v + raise)));
      haloed(g, curve, theme.formant, theme.halo, 1.75);
    },
    [data, prediction, line, harmonics, shape, theme],
  );
  return (
    <div
      role="img"
      aria-label={`${label}, 0 to the highest ${harmonics ? "harmonic" : "frequency"}, 80 dB range`}
      onClick={pick && ((e) => {
        const box = e.currentTarget.getBoundingClientRect();
        pick(((e.clientX - box.left) / box.width) * data.axis.xmax);
      })}
    >
      <Canvas draw={draw} className="spectrum" />
    </div>
  );
}

/** Cross-section from the glottis to the lips. */
function Tract({ data: { tract } }: { data: VocalTract }) {
  const theme = useTheme();
  const draw = useCallback<Draw>(
    (g, { width, height }) => {
      const { axis, area } = tract;
      const font = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.7;
      setFont(g, font);
      g.textBaseline = "alphabetic";
      const [top, bottom] = [font * 1.4, height - font * 1.6];
      const most = area.reduce((a, b) => Math.max(a, b), 0);
      const y = (v: number) => bottom - (v / most) * (bottom - top);
      g.beginPath();
      g.moveTo(0, bottom);
      area.forEach((v, i) => {
        g.lineTo((i / axis.nx) * width, y(v));
        g.lineTo(((i + 1) / axis.nx) * width, y(v));
      });
      g.lineTo(width, bottom);
      g.globalAlpha = 0.18;
      g.fillStyle = theme.wave;
      g.fill();
      g.globalAlpha = 1;
      g.strokeStyle = theme.wave;
      g.lineWidth = 1.25;
      g.stroke();
      g.fillStyle = theme.muted;
      const right = `lips, ${fixed(axis.xmax * 100, 0)} cm`;
      const line = height - font * 0.4;
      g.fillText("glottis", 0, line);
      g.fillText(right, width - g.measureText(right).width, line);
    },
    [tract, theme],
  );
  return (
    <div role="img" aria-label="Cross-section of the vocal tract from the glottis to the lips">
      <Canvas draw={draw} className="spectrum tract" />
    </div>
  );
}

/** The voice without its formants. */
function VoiceSource() {
  const playing = useApp((s) => s.playing?.what === "source");
  return (
    <div className="point-buttons">
      <Button icon={playing ? "stop" : "play"} label={playing ? "Stop" : "Play voice source"} alternative={["Play voice source", "Stop"]} onClick={() => (playing ? stopPlaying() : void play("source"))} />
      <Button label="Save as WAV" name="Save voice source as WAV" onClick={saveSource} />
    </div>
  );
}

function Prediction({ data, spectrum }: { data: VocalTract; spectrum: LtasData | null }) {
  return (
    <>
      <Spectrum data={spectrum ?? data.spectrum} prediction={data} label="Spectrum with the curve of linear prediction and its formants" />
      <table className="values columns">
        <thead><tr><th scope="col">Hz, at {fixed(data.time, 3)} s</th><th scope="col">Frequency</th><th scope="col">Bandwidth</th></tr></thead>
        <tbody>
          {data.formants.map((f, i) => (
            <tr key={i}><th scope="row">F{i + 1}</th><td>{fixed(f.frequency, 0)}</td><td>{fixed(f.bandwidth, 0)}</td></tr>
          ))}
        </tbody>
      </table>
      <h4>Vocal tract, relative cross-section estimated from the sound</h4>
      <Tract data={data} />
      <VoiceSource />
    </>
  );
}

const shown = new WeakMap<LtasData, LtasData>();
/** From the first harmonic on, each at its number: the engine gives bands around these, and one for the constant pressure. */
function harmonicsOf(d: LtasData): LtasData {
  let h = shown.get(d);
  if (!h) shown.set(d, (h = { axis: { xmin: 0, xmax: d.axis.nx, nx: d.axis.nx - 1, dx: 1, x1: 1 }, db: d.db.subarray(1) }));
  return h;
}

type MorePatch = Partial<Doc["more"]>;
const changeMore = (patch: (m: Doc["more"]) => MorePatch, key: string) => edit((d) => ({ ...d, more: { ...d.more, ...patch(d.more) } }), `more.${key}`);

/** Very small numbers, such as energies in Pa² s. */
const scientific = (v: number | null | undefined) => (v === null || v === undefined ? "–" : v === 0 ? "0" : v.toExponential(3).replace("-", "−"));

function MoreSpectrum() {
  const { more } = useDoc();
  const { value, error } = useApp((s) => s.more);
  const spectrum = value?.spectrum;
  return (
    <>
      <BandInput label="Band" value={more.spectrum.band} set={(band) => changeMore((m) => ({ spectrum: { ...m.spectrum, band } }), "band")} />
      <table className="values">
        <tbody>
          <Row label="Energy of the band, Pa² s" value={scientific(spectrum?.bandEnergy)} />
          <Row label="Density in the band, Pa²/Hz²" value={scientific(spectrum?.bandDensity)} />
        </tbody>
      </table>
      <BandInput label="Low band" value={more.spectrum.low} set={(low) => changeMore((m) => ({ spectrum: { ...m.spectrum, low } }), "low")} />
      <BandInput label="High band" value={more.spectrum.high} set={(high) => changeMore((m) => ({ spectrum: { ...m.spectrum, high } }), "high")} />
      <table className="values">
        <tbody>
          <Row label="High − low, energy" value={fixed(spectrum?.energyDifference, 2)} unit="dB" />
          <Row label="High − low, density" value={fixed(spectrum?.densityDifference, 2)} unit="dB" />
        </tbody>
      </table>
      {(error ?? value?.problems.spectrum) && <p className="problem">{error ?? value!.problems.spectrum}</p>}
    </>
  );
}

function MoreAverage() {
  const { more, ltasOf } = useDoc();
  const { value, error } = useApp((s) => s.more);
  const { low, high, peak, environment, trend } = more.ltas;
  const set = (patch: Partial<typeof more.ltas>, key: string) => changeMore((m) => ({ ltas: { ...m.ltas, ...patch } }), key);
  const line = value?.ltas?.trend;
  if (ltasOf === "harmonics") return <p className="hint">Slopes and trends are those of bands: choose Everything or Voice only.</p>;
  return (
    <>
      <BandInput label="Low band" value={low} set={(b) => set({ low: b }, "ltas.low")} />
      <BandInput label="High band" value={high} set={(b) => set({ high: b }, "ltas.high")} />
      <table className="values"><tbody><Row label="Slope: high − low" value={fixed(value?.ltas?.slope, 2)} unit="dB" /></tbody></table>
      <BandInput label="Peak band" value={peak} set={(b) => set({ peak: b }, "ltas.peak")} />
      <BandInput label="Around it" value={environment} set={(b) => set({ environment: b }, "ltas.environment")} />
      <table className="values"><tbody><Row label="Height of the peak" value={fixed(value?.ltas?.peakHeight, 2)} unit="dB" /></tbody></table>
      <BandInput label="Trend line" value={trend.band} set={(band) => set({ trend: { ...trend, band } }, "ltas.trend")} />
      <Field label="Straight over">
        {(id) => (
          <select id={id} value={String(trend.logarithmic)} onChange={(e) => set({ trend: { ...trend, logarithmic: e.target.value === "true" } }, "ltas.logarithmic")}>
            <option value="false">Frequency</option>
            <option value="true">Its logarithm</option>
          </select>
        )}
      </Field>
      <Field label="Fit">
        {(id) => (
          <select id={id} value={trend.fit} onChange={(e) => set({ trend: { ...trend, fit: e.target.value as typeof trend.fit } }, "ltas.fit")}>
            <option value="robust">Robust</option>
            <option value="leastSquares">Least squares</option>
          </select>
        )}
      </Field>
      <table className="values">
        <tbody>
          <Row label={`Trend (tilt), dB per ${trend.logarithmic ? "decade" : "kHz"}`} value={fixed(scaled(line?.slope, trend.logarithmic ? 1 : 1000), 2)} />
        </tbody>
      </table>
      {(error ?? value?.problems.ltas) && <p className="problem">{error ?? value!.problems.ltas}</p>}
    </>
  );
}

/** Takes a fifth of the time spoken, so for long ranges only when somebody wants it. */
function Gne({ from, to }: { from: number; to: number }) {
  const { value, error, pending } = useApp((s) => s.gne);
  const id = useApp((s) => s.recording!.analysed.id);
  const key = rangeKey(id, from, to);
  const asked = useApp((s) => s.gneFor === key);
  if (to - from > GNE_AT_ONCE && !asked) {
    return (
      <tr>
        <th scope="row">Glottal-to-noise excitation ratio</th>
        <td colSpan={2}><button type="button" className="link" onClick={() => store.set({ gneFor: key })}>Measure</button></td>
      </tr>
    );
  }
  return <Row label="Glottal-to-noise excitation ratio" value={error || value?.problems.gne ? "–" : fixed(value?.gne, 3)} pending={pending && !value} />;
}

function SpectrumGroup({ cursor }: { cursor: boolean }) {
  const open = useApp((s) => s.spectrumOpen);
  const type = useApp((s) => s.spectrumType);
  const spectrum = useApp((s) => s.spectrum);
  const ltas = useApp((s) => s.ltas);
  const tract = useApp((s) => s.tract);
  const whole = useApp((s) => s.selection === null);
  const { ltasBandwidth, ltasOf, lpc } = useDoc();
  const more = useApp((s) => s.moreSpectrum);
  const trend = useApp((s) => s.trend.value);
  const id = useApp((s) => s.recording!.analysed.id);
  const selection = useApp((s) => s.selection);
  const duration = useApp((s) => s.view.duration);
  const [peak, setPeak] = useState<{ of: unknown; found: { frequency: number; level: number } | null } | null>(null);
  const findPeak = (hz: number) => {
    const { from, to } = selection ?? { from: 0, to: duration };
    void engine.nearestPeak(id, from, to, hz).then((found) => setPeak({ of: spectrum.value, found }), () => setPeak(null));
  };
  const m = spectrum.value?.moments;
  const { value, error } = type === "average" ? ltas : type === "prediction" ? tract : spectrum;
  return (
    <details
      className="group"
      open={open}
      onToggle={(e) => store.set({ spectrumOpen: e.currentTarget.open })}
    >
      <summary>Spectrum</summary>
      <Field label="Type">
        {(id) => (
          <select id={id} value={type} onChange={(e) => store.set({ spectrumType: e.target.value as typeof type })}>
            <option value="spectrum">Spectrum</option>
            <option value="average">Long-term average</option>
            <option value="prediction">Linear prediction</option>
          </select>
        )}
      </Field>
      {type === "average" && (
        <Field label="Bandwidth" unit="Hz">
          {(id) => (
            <NumberInput id={id} value={ltasBandwidth} positive onDone={finishGesture}
              onChange={(v) => edit((d) => ({ ...d, ltasBandwidth: v! }), "ltasBandwidth")} />
          )}
        </Field>
      )}
      {type === "average" && (
        <Field label="Average of">
          {(id) => (
            <select id={id} value={ltasOf} onChange={(e) => edit((d) => ({ ...d, ltasOf: e.target.value as typeof ltasOf }))}>
              <option value="all">Everything</option>
              <option value="voice">Voice only, pitch-corrected</option>
              <option value="harmonics">Harmonics</option>
            </select>
          )}
        </Field>
      )}
      {type === "prediction" && (
        <Field label="Prediction order">
          {(id) => (
            <NumberInput id={id} value={lpc.order} min={1} max={200} integer onDone={finishGesture}
              onChange={(v) => edit((d) => ({ ...d, lpc: { ...d.lpc, order: v! } }), "lpc.order")} />
          )}
        </Field>
      )}
      {type === "prediction"
        ? whole && <p className="hint">Select a part, or place the cursor, to see one moment.</p>
        : cursor && <p className="problem">Select a part to see its spectrum.</p>}
      {error && <p className="problem">{error}</p>}
      {type === "prediction"
        ? tract.value && !whole && <Prediction data={tract.value} spectrum={spectrum.value} />
        : value && !cursor && (
          <Spectrum
            data={type === "average" && ltasOf === "harmonics" ? harmonicsOf(value as LtasData) : (value as LtasData)}
            line={type === "average" && more ? trend : null}
            harmonics={type === "average" && ltasOf === "harmonics"}
            pick={type === "spectrum" ? findPeak : undefined}
            label={type === "average" ? "Long-term average spectrum" : "Spectrum"}
          />
        )}
      {type === "spectrum" && !cursor && (
        <p className="hint" role="status">
          {peak && peak.of === spectrum.value ? (peak.found ? `Peak at ${fixed(peak.found.frequency, 1)} Hz, ${fixed(peak.found.level, 1)} dB/Hz` : "No peak there") : "Click the spectrum for the nearest peak."}
        </p>
      )}
      {type === "spectrum" && spectrum.value && !cursor && (
        <table className="values">
          <tbody>
            <Row label="Centre of gravity" value={fixed(m?.centreOfGravity, 0)} unit="Hz" />
            <Row label="Standard deviation" value={fixed(m?.standardDeviation, 0)} unit="Hz" />
            <Row label="Skewness" value={fixed(m?.skewness, 3)} />
            <Row label="Kurtosis" value={fixed(m?.kurtosis, 3)} />
          </tbody>
        </table>
      )}
      {type !== "prediction" && !cursor && value && (
        <>
          <button type="button" className="more" aria-label={more ? "Fewer values of the spectrum" : "More values of the spectrum"} aria-expanded={more} onClick={() => store.set({ moreSpectrum: !more })}>
            {more ? "Less" : "More"}
          </button>
          {more && (type === "spectrum" ? <MoreSpectrum /> : <MoreAverage />)}
        </>
      )}
    </details>
  );
}

/** For recordings with several channels: what is analysed, and what is heard. */
export function Channels() {
  const n = useApp((s) => s.recording?.info.channels ?? 1);
  const heard = useApp((s) => s.heard);
  const { channel } = useDoc();
  if (n < 2) return null;
  const choice = (label: string, all: string, value: number | null, set: (v: number | null) => void) => (
    <Field label={label}>
      {(id) => (
        <select id={id} value={value ?? ""} onChange={(e) => set(e.target.value === "" ? null : Number(e.target.value))}>
          <option value="">{all}</option>
          {Array.from({ length: n }, (_, i) => <option key={i} value={i}>Channel {i + 1}</option>)}
        </select>
      )}
    </Field>
  );
  return (
    <section>
      {choice("Analyse", "Mean of all channels", channel, analyseChannel)}
      {choice("Hear", "All channels", heard, (v) => store.set({ heard: v }))}
    </section>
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

/** `purpose`: what to select a vowel for. */
export function VoicelessNote({ from, to, purpose }: { from: number; to: number; purpose: string }) {
  const pitch = useApp((s) => s.pitch.value);
  const share = useMemo(() => (pitch && from < to ? voiceless(pitch, { from, to }) : null), [pitch, from, to]);
  if (share === null || share <= VOICELESS) return null;
  return <p className="hint">{share > 0.95 ? "Voiceless" : share > 0.5 ? "Mostly voiceless" : "Partly voiceless"}: select a vowel {purpose}.</p>;
}

/** What to know before trusting the formants: noise in the range, and a ceiling that hardly fits the voice. */
function FormantNotes({ from, to }: { from: number; to: number }) {
  const doc = useDoc();
  const medianPitch = useApp((s) => s.medianPitch);
  return (
    <>
      <VoicelessNote from={from} to={to} purpose="for its formants" />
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

/** Which ceilings were chosen in the range, when they can differ. */
function UsedCeilings({ data, from, to }: { data: FormantData; from: number; to: number }) {
  const { ceiling, axis } = data;
  if (!ceiling) return null;
  const last = axis.nx - 1;
  const at = (t: number) => Math.min(Math.max((t - axis.x1) / axis.dx, 0), last);
  const used = from === to ? ceiling.slice(Math.round(at(from)), Math.round(at(from)) + 1) : ceiling.slice(Math.ceil(at(from)), Math.floor(at(to)) + 1);
  if (!used.length) return null;
  const [lo, hi] = [used.reduce((a, b) => Math.min(a, b)), used.reduce((a, b) => Math.max(a, b))];
  return <p className="hint">{lo === hi ? `Ceiling ${fixed(lo, 0)} Hz` : `Ceilings ${fixed(lo, 0)} to ${fixed(hi, 0)} Hz`}</p>;
}

/** The candidates for the ceiling, how well each fits the selection, and a choice for this stretch only. */
function CeilingChooser() {
  const open = useApp((s) => s.ceilingsOpen);
  const { value, error, pending } = useApp((s) => s.ceilings);
  const standard = useApp((s) => s.defaults?.automaticCeiling);
  const selection = useApp((s) => s.selection)!;
  const choices = useDoc().settings.formant.automaticCeiling?.choices;
  // A choice shows at once; the engine confirms it with the next result.
  const chosen = choices?.findLast((c) => c.from <= selection.from && c.to >= selection.to)?.candidate ?? value?.current;
  const choose = (candidate: number) => edit((d) => withCeilingChoice(d, { from: selection.from, to: selection.to, candidate }, standard!));
  return (
    <>
      <button type="button" className="more" aria-expanded={open} onClick={() => store.set({ ceilingsOpen: !open })}>Ceiling for this selection</button>
      {open && error && <p className="problem">{error}</p>}
      {open && !value && pending && <p className="measuring" role="status">Trying ceilings…</p>}
      {open && value && (
        <table className="values columns ceilings">
          <thead><tr><th scope="col">Ceiling, Hz</th><th scope="col">Stress</th><th></th></tr></thead>
          <tbody>
            {value.ceilings.map((hz, i) => (
              <tr key={i} className={i === value.best ? "best" : undefined}>
                <th scope="row">
                  <label><input type="radio" name="ceiling" checked={i === chosen} onChange={() => choose(i)} />{fixed(hz, 0)}</label>
                </th>
                <td>{fixed(value.stresses[i], 1)}</td>
                <td>{i === value.best ? "lowest" : ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {open && value && <p className="hint">Stress is how far the formants are from smooth curves. The lowest is often right, not always: compare the spectrogram.</p>}
    </>
  );
}

function MoreFormants({ m }: { m: Measurements }) {
  const n = m.formantCount;
  return (
    <div className="sideways">
      <table className="values columns more-formants">
        <thead>
          <tr>
            <th scope="col">Hz</th><th scope="col">Min</th><th scope="col">at s</th><th scope="col">Max</th><th scope="col">at s</th>
            <th scope="col"><abbr title="From the start to the end of the selection, by a parabola through the frames">Hz/ms</abbr></th>
          </tr>
        </thead>
        <tbody>
          {m.formants.map((f, i) => (
            <tr key={i}>
              <th scope="row">F{i + 1}</th>
              <td>{fixed(f.minimum, 0)}</td><td>{fixed(f.timeOfMinimum, 3)}</td><td>{fixed(f.maximum, 0)}</td><td>{fixed(f.timeOfMaximum, 3)}</td>
              <td>{fixed(scaled(f.slope, 1e-3), 2)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {n && <p className="hint">Formants in a frame: {n.minimum === n.maximum ? n.minimum : `${n.minimum} to ${n.maximum}`}</p>}
    </div>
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
  const moreFormants = useApp((s) => s.moreFormants);
  const morePitch = useApp((s) => s.morePitch);
  const pulses = useApp((s) => s.correcting === "pulses");
  const tracks = useApp((s) => s.formants.value);
  const analysing = useApp((s) => s.formants.pending);
  const selected = useApp((s) => s.selection !== null);
  const choices = doc.settings.formant.automaticCeiling?.choices.length ?? 0;
  const audapter = doc.settings.formant.audapter !== null;
  return (
    <div className={`measurements${outdated ? " outdated" : ""}`} aria-busy={pending || outdated}>
      <TimeRange />
      <Channels />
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
            {!cursor && (
              <button type="button" className="more" aria-label={morePitch ? "Fewer pitch values" : "More pitch values"} aria-expanded={morePitch} onClick={() => store.set({ morePitch: !morePitch })}>
                {morePitch ? "Less" : "More"}
              </button>
            )}
            {!cursor && morePitch && (
              <table className="values">
                <tbody>
                  <Row label="Mean absolute slope" value={fixed(pitch?.meanAbsoluteSlope, digits)} unit={`${short}/s`} />
                  <Row label="Without octave jumps" value={fixed(m.pitchSlopeWithoutOctaveJumps, 2)} unit="st/s" />
                </tbody>
              </table>
            )}
            <CorrectPitch />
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
            {(pending && !outdated) || analysing
              ? <p className="measuring" role="status">Analysing…</p>
              : tracks && <UsedCeilings data={tracks} from={m.from} to={m.to} />}
            <div className="more-and-switch">
              {!cursor && (
                <button type="button" className="more" aria-label={moreFormants ? "Fewer formant values" : "More formant values"} aria-expanded={moreFormants} onClick={() => store.set({ moreFormants: !moreFormants })}>
                  {moreFormants ? "Less" : "More"}
                </button>
              )}
              <AudapterSwitch />
            </div>
            <AudapterControls from={m.from} to={m.to} />
            {!cursor && moreFormants && <MoreFormants m={m} />}
            {!cursor && selected && !audapter && <CeilingChooser />}
            {choices > 0 && !audapter && (
              <p className="hint">
                Ceiling chosen by hand in {choices === 1 ? "1 stretch" : `${choices} stretches`}.{" "}
                <button type="button" className="link" onClick={() => edit(withoutCeilingChoices)}>Undo all</button>
              </p>
            )}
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
                      <Gne from={m.from} to={m.to} />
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
              <CorrectPulses />
            </Group>
          )}
          {/* At a cursor there is no voice report, but it is where a pulse is added. */}
          {cursor && pulses && <Group label="Voice quality"><CorrectPulses /></Group>}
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
