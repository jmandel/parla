// Recording in progress: time, level, the last seconds as waveform, spectrogram and pitch, and Stop.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { openMicrophone, report } from "../actions";
import { LIVE_SECONDS, Live } from "../audio/live";
import { type Recorder, startRecording } from "../audio/recorder";
import { DYNAMIC_RANGE } from "../doc/doc";
import { type Draw, type Layout, Canvas, layoutFor, plotOf } from "../draw/canvas";
import { shaded, strongest } from "../draw/spectrogram";
import { type Scale, drawAxis, haloed, yOf } from "../draw/tracks";
import { useTheme } from "../draw/theme";
import { clock } from "../format";
import { openWords, prepareWords } from "../words/words";
import { store, useApp } from "../store";
import { Button } from "./controls";
import { useTrackLayout } from "./tracks";

const FLOOR = -60;
const PITCH: Scale = { lo: 50, hi: 450 };

function Picture({ live, layout, tick }: { live: Live; layout: Layout; tick: number }) {
  const theme = useTheme();
  // A new picture for every tick.
  const wave = useCallback<Draw>(
    (g, { height }) => {
      const plot = plotOf(layout);
      const now = live.seconds;
      const columns = Math.floor(plot.width);
      const e = live.extremes(now - LIVE_SECONDS, now, columns);
      g.fillStyle = theme.line;
      g.fillRect(plot.left, Math.round(height / 2), plot.width, 1);
      g.fillStyle = theme.wave;
      for (let c = 0; c < columns; c++) {
        if (Number.isNaN(e[c * 2]!)) continue;
        const top = Math.round((height / 2) * (1 - e[c * 2 + 1]!));
        g.fillRect(plot.left + c, top, 1, Math.max(1, Math.round((height / 2) * (1 - e[c * 2]!)) - top));
      }
    },
    [live, layout, theme, tick],
  );
  const analysis = useCallback<Draw>(
    (g, size) => {
      const plot = plotOf(layout);
      const now = live.seconds;
      const x = (t: number) => Math.round(plot.left + (1 - (now - t) / LIVE_SECONDS) * plot.width);
      // In steps of 5 dB, so that the shading is steady.
      const max = Math.max(20, Math.ceil(Math.max(...live.pieces.map((p) => strongest(p.data))) / 5) * 5);
      let top = 5000;
      g.save();
      g.beginPath();
      g.rect(plot.left, 0, plot.width, size.height);
      g.clip();
      for (const { offset, from, to, data } of live.pieces) {
        const { time, frequency } = data;
        top = frequency.xmax;
        const column = (t: number) => Math.min(Math.max((t - offset - time.x1) / time.dx + 0.5, 0), time.nx);
        const [a, b] = [column(from), column(to)];
        if (b > a) g.drawImage(shaded(data, max, DYNAMIC_RANGE, theme), a, 0, b - a, frequency.nx, x(from), 0, x(to) - x(from), size.height);
      }
      const path = new Path2D();
      let last = -1;
      for (const p of live.pitch) {
        if (Number.isNaN(p.hz)) {
          last = -1;
          continue;
        }
        const y = yOf(PITCH, size.height, p.hz);
        if (last >= 0 && p.time - last < 0.05) path.lineTo(x(p.time), y);
        else path.moveTo(x(p.time), y);
        last = p.time;
      }
      haloed(g, path, theme.pitch, theme.halo, 2.5);
      g.restore();
      drawAxis(g, { side: "left", scale: { lo: 0, hi: top }, unit: "Hz", colour: theme.muted }, layout, size, theme);
      drawAxis(g, { side: "right", scale: PITCH, unit: "Hz", colour: theme.pitch }, layout, size, theme);
    },
    [live, layout, theme, tick],
  );
  return (
    <>
      <Canvas draw={wave} className="wave" />
      <Canvas draw={analysis} className="live-analysis" />
    </>
  );
}

export function Microphone() {
  const defaults = useApp((s) => s.defaults);
  const chosen = useApp((s) => s.input);
  const [recorder, setRecorder] = useState<Recorder | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const [tick, setTick] = useState(0);
  const [clipped, setClipped] = useState(false);
  const db = useRef(FLOOR);
  const stage = useRef<HTMLDivElement>(null);
  const layout = useTrackLayout(stage, layoutFor);
  const done = useRef(false);

  useEffect(() => {
    if (!defaults) return;
    let closed = false;
    let mine: Recorder | null = null;
    let view: Live | null = null;
    const early: Float32Array[] = [];
    done.current = false;
    setClipped(false);
    startRecording(chosen, (block) => {
      // Blocks can arrive before the rate is known here.
      if (view) view.add(block);
      else early.push(block);
    }).then(
      (r) => {
        if (closed) return r.cancel();
        mine = r;
        view = new Live(r.sampleRate, defaults);
        for (const b of early) view.add(b);
        setRecorder(r);
        setLive(view);
        prepareWords();
      },
      (e) => {
        if (closed) return;
        report(e);
        store.set({ microphone: false });
      },
    );
    let frame = 0;
    const next = () => {
      frame = requestAnimationFrame(next);
      if (!view) return;
      const peak = view.takePeak();
      const now = peak > 0 ? Math.max(FLOOR, 20 * Math.log10(peak)) : FLOOR;
      db.current = Math.max(now, db.current - 1);
      if (peak >= 0.999) setClipped(true);
      setTick((n) => n + 1);
    };
    next();
    return () => {
      closed = true;
      cancelAnimationFrame(frame);
      view?.stop();
      if (!done.current) mine?.cancel();
      setRecorder(null);
      setLive(null);
    };
  }, [defaults, chosen]);

  const finish = async () => {
    if (!recorder || done.current) return;
    done.current = true;
    const { samples, sampleRate } = await recorder.finish();
    store.set({ microphone: false });
    await openMicrophone(samples, sampleRate);
    if (store.get().recording && samples.length) openWords();
  };
  const latest = useRef(finish);
  latest.current = finish;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLSelectElement || (e.target as Element).closest?.("button")) return;
      if (e.key === " " || e.key === "Enter") {
        e.preventDefault();
        void latest.current();
      } else if (e.key === "Escape") store.set({ microphone: false });
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);

  const inputs = useMemo(() => recorder?.inputs ?? [], [recorder]);
  const level = Math.round(db.current);
  return (
    <div className="microphone">
      <div className="controls">
        <div className="bar">
          <Button icon="stop" label="Stop" keys="Space" primary disabled={!recorder} onClick={() => void finish()} />
          <Button label="Cancel" keys="Escape" onClick={() => store.set({ microphone: false })} />
        </div>
        <div className="bar meter">
          <div className="time" role="timer">{clock(live?.seconds ?? 0)}</div>
          <div className={`level${clipped ? " clipped" : ""}`} role="meter" aria-label="Level" aria-valuemin={FLOOR} aria-valuemax={0} aria-valuenow={level} aria-valuetext={`${level} dB`}>
            <div style={{ width: `${(1 - db.current / FLOOR) * 100}%` }} />
          </div>
        </div>
        {inputs.length > 1 && (
          <select aria-label="Microphone" value={recorder!.input} onChange={(e) => store.set({ input: e.target.value })}>
            {inputs.map((i) => (
              <option key={i.id} value={i.id}>{i.label}</option>
            ))}
          </select>
        )}
      </div>
      <div className="notes" role="status">
        {!recorder && <p>Waiting for the microphone</p>}
        {clipped && <p className="problem">Too loud: the recording is clipped.</p>}
        {!!recorder?.processing.length && (
          <p className="problem">The browser keeps {recorder.processing.join(" and ")} on, which alters the voice.</p>
        )}
      </div>
      <div className="stage" ref={stage} role="img" aria-label="Waveform, spectrogram and pitch of the last seconds">
        {live && layout && <Picture live={live} layout={layout} tick={tick} />}
      </div>
    </div>
  );
}
