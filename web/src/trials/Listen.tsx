// All trials one after the other without the silences. A key marks the trial just heard.
import { memo, useEffect, useMemo, useRef, useState } from "react";
import * as player from "../audio/player";
import { Button } from "../ui/controls";
import { useKeys } from "./keys";
import { type Heard, meantAt, playingAt, series } from "./model";
import { chooseOrder, hear, markBad, report, settings, store, theEngine, useSettings, useTrials } from "./session";
import type { TrialInfo, TrialSketch } from "./engine/types";

/** Trials joined into one piece of sound; the next piece is made while this one plays. */
const PIECE = 12;

interface Piece {
  heard: Heard[];
  samples: Float32Array;
}

/** Plays from a trial on. What plays is `State.trial`, so the picture, the keys and the place to go on always agree. */
class Listening {
  #run = 0;
  #piece: Piece | null = null;
  #last: { trial: number; at: number } | null = null;
  constructor(private readonly list: number[], private readonly onChange: (playing: boolean) => void, private readonly onMark: (trial: number) => void) {}

  get playing(): boolean {
    return this.#piece !== null;
  }

  async #make(from: number): Promise<Piece> {
    const { session, sketches } = store.get();
    const rate = session!.sampleRate;
    const trials = this.list.slice(from, from + PIECE);
    const parts = await Promise.all(trials.map(async (trial) => {
      const all = await theEngine().samples(trial);
      const sound = sketches.get(trial)?.sound ?? { from: 0, to: all.length / rate };
      return { trial, samples: all.subarray(Math.round(sound.from * rate), Math.round(sound.to * rate)) };
    }));
    const heard = series(parts.map((p) => ({ trial: p.trial, length: p.samples.length / rate })));
    const end = heard.at(-1);
    const next = this.list[from + PIECE] === undefined ? 0 : 0.15;
    const samples = new Float32Array(Math.ceil(((end?.to ?? 0) + next) * rate) + 1);
    parts.forEach((p, i) => samples.set(p.samples, Math.round(heard[i]!.from * rate)));
    return { heard, samples };
  }

  async play(trial: number): Promise<void> {
    const run = ++this.#run;
    player.stop();
    this.#piece = null;
    this.onChange(true);
    try {
      let at = Math.max(0, this.list.indexOf(trial));
      let next = this.#make(at);
      while (run === this.#run && at < this.list.length) {
        const piece = await next;
        if (run !== this.#run) return;
        next = this.#make(at + PIECE);
        next.catch(() => {});
        const ended = new Promise<void>((resolve) => void player.play([piece.samples], store.get().session!.sampleRate, resolve).catch((e) => {
          report(e);
          resolve();
        }));
        this.#piece = piece;
        this.#follow(run);
        await ended;
        if (run !== this.#run) return;
        hear(piece.heard.map((h) => h.trial));
        at += PIECE;
      }
      if (run === this.#run) this.stop();
    } catch (e) {
      if (run === this.#run) {
        this.stop();
        report(e);
      }
    }
  }

  #follow(run: number): void {
    const frame = () => {
      const t = player.position();
      if (run !== this.#run || !this.#piece) return;
      if (t !== null) {
        const { heard } = this.#piece;
        const i = playingAt(heard, t);
        if (store.get().trial !== heard[i]!.trial) store.set({ trial: heard[i]!.trial });
        if (i > 0) hear(heard.slice(0, i).map((h) => h.trial));
      }
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }

  stop(): void {
    this.#run++;
    this.#piece = null;
    player.stop();
    this.onChange(false);
  }

  /** The trial that a key pressed now means. */
  meant(): number | null {
    const t = player.position();
    const { trial } = store.get();
    if (!this.#piece || t === null) return trial;
    const { heard } = this.#piece;
    const i = playingAt(heard, t);
    const m = meantAt(heard, t);
    // Just after a piece began, the trial before is the last one of the piece before.
    if (i === 0 && m === 0 && t < 0.4) return this.list[this.list.indexOf(heard[0]!.trial) - 1] ?? heard[0]!.trial;
    return heard[m]!.trial;
  }

  mark(): void {
    const trial = this.meant();
    if (trial === null) return;
    markBad([trial], !settings().trials[trial]?.bad);
    this.#last = { trial, at: performance.now() };
    this.onMark(trial);
  }

  again(): void {
    // Shortly after a mark, "again" means the marked trial.
    const recent = this.#last && performance.now() - this.#last.at < 2500 ? this.#last.trial : null;
    const trial = recent ?? this.meant();
    if (trial !== null) void this.play(trial);
  }

  move(by: 1 | -1): void {
    const { trial } = store.get();
    const to = this.list[(trial === null ? -1 : this.list.indexOf(trial)) + by];
    if (to === undefined) return;
    store.set({ trial: to });
    if (this.playing) void this.play(to);
  }
}

const Sketch = memo(function Sketch({ sketch, scale }: { sketch: TrialSketch | undefined; scale: number }) {
  const d = useMemo(() => {
    if (!sketch) return "";
    let path = "";
    const n = sketch.peaks.length / 2;
    for (let i = 0; i < n; i++) {
      const y = (v: number) => 50 - 48 * Math.max(-1, Math.min(1, v / scale));
      const [lo, hi] = [y(sketch.peaks[2 * i]!), y(sketch.peaks[2 * i + 1]!)];
      path += `M${i + 0.5} ${(hi - 1).toFixed(1)}V${(lo + 1).toFixed(1)}`;
    }
    return path;
  }, [sketch, scale]);
  return <svg viewBox="0 0 60 100" preserveAspectRatio="none" aria-hidden="true"><path d={d} /></svg>;
});

const Cell = memo(function Cell(p: {
  info: TrialInfo; sketch: TrialSketch | undefined; scale: number; now: boolean; heard: boolean; bad: boolean; doubt: string | undefined; onPlay: (t: number) => void;
}) {
  const { info } = p;
  const state = [p.bad && "bad", !p.heard && "not heard yet", p.doubt ?? info.problem].filter(Boolean).join(", ");
  return (
    <button
      type="button"
      className={`cell${p.now ? " now" : ""}${p.heard ? " heard" : ""}${p.bad ? " bad" : ""}`}
      data-trial={info.trial}
      aria-label={`Trial ${info.trial}, ${info.word}${state ? `: ${state}` : ""}`}
      aria-current={p.now || undefined}
      title={p.doubt ?? info.problem ?? undefined}
      disabled={info.problem !== null}
      onClick={() => p.onPlay(info.trial)}
    >
      <span className="n">{info.trial}</span>
      <span className="word">{info.word}</span>
      {p.doubt && <span className="doubt" aria-hidden="true">?</span>}
      <Sketch sketch={p.sketch} scale={p.scale} />
    </button>
  );
});

export function Listen() {
  const session = useTrials((s) => s.session)!;
  const sketches = useTrials((s) => s.sketches);
  const now = useTrials((s) => s.trial);
  const heard = useTrials((s) => s.heard);
  const review = useTrials((s) => s.review);
  const listening = useTrials((s) => s.listening);
  const work = useSettings();
  const list = useMemo(() => session.trials.filter((t) => !t.problem).map((t) => t.trial), [session]);
  /** The trial that the last key meant, which may be the one before. */
  const [marked, setMarked] = useState<number | null>(null);
  const player = useMemo(() => new Listening(list, (on) => store.set({ listening: on }), setMarked), [list]);
  const grid = useRef<HTMLDivElement>(null);
  useEffect(() => () => player.stop(), [player]);

  const from = () => (now !== null && list.includes(now) ? now : list.find((t) => !heard.has(t)) ?? list[0]);
  const toggle = () => {
    const trial = from();
    if (player.playing || store.get().listening) player.stop();
    else if (trial !== undefined) void player.play(trial);
  };
  const all = heard.size >= list.length;
  useKeys({
    Enter: () => all && !listening && chooseOrder(),
    " ": toggle, b: () => player.mark(), r: () => player.again(),
    ArrowLeft: () => player.move(-1), ArrowRight: () => player.move(1), ArrowUp: () => player.move(-1), ArrowDown: () => player.move(1),
  });

  useEffect(() => {
    grid.current?.querySelector(`[data-trial="${now}"]`)?.scrollIntoView({ block: "nearest" });
  }, [now]);

  // The same scale for all trials, so that a quiet one looks quiet; one knock on the microphone must not flatten the rest.
  const scale = useMemo(() => {
    const tops = [...sketches.values()].map((s) => s.peaks.reduce((m, v) => Math.max(m, Math.abs(v)), 0)).sort((a, b) => a - b);
    return tops.length ? Math.max(tops[Math.floor(tops.length * 0.9)]!, 1e-6) : 1;
  }, [Math.floor(sketches.size / 40), sketches.size === session.trials.length]);
  const doubts = useMemo(() => new Map(review?.queue.flatMap((q) => {
    const d = q.doubts.find((d) => HEARD.has(d.kind));
    return d ? [[q.trial, d.reason] as const] : [];
  })), [review]);
  const info = now === null ? undefined : session.trials.find((t) => t.trial === now);
  const play = useMemo(() => (t: number) => void player.play(t), [player]);
  const bad = now !== null && !!work.trials[now]?.bad;

  return (
    <main className="listen">
      <div className="bar" role="toolbar" aria-label="Listening">
        <Button icon={listening ? "stop" : "play"} label={listening ? "Pause" : "Play all"} alternative={listening ? "Play all" : "Pause"} keys="Space" primary={!all} onClick={toggle} />
        <Button label={bad && !listening ? "Not bad" : "Mark as bad"} alternative="Mark as bad" keys="B" disabled={now === null} onClick={() => player.mark()} />
        <Button label="Again" keys="R" disabled={now === null} onClick={() => player.again()} />
        <p className="status" role="status">
          {info ? <><b>{info.trial} {info.word}</b>{work.trials[info.trial]?.bad ? " bad" : ""}{doubts.has(info.trial) ? ` ${doubts.get(info.trial)}` : ""}</> : null}
          {marked !== null && marked !== now && <span className="detail"> {marked} {session.trials.find((t) => t.trial === marked)?.word}: {work.trials[marked]?.bad ? "marked as bad" : "not bad"}</span>}
        </p>
        {all && !listening ? <Button label="All heard: LPC order" keys="Enter" primary onClick={chooseOrder} /> : <span className="detail">{heard.size} of {list.length} heard</span>}
      </div>
      <div ref={grid} className="sheet" role="group" aria-label="Trials">
        {session.trials.map((t) => (
          <Cell
            key={t.trial} info={t} sketch={sketches.get(t.trial)} scale={scale} now={t.trial === now} heard={heard.has(t.trial)} bad={!!work.trials[t.trial]?.bad}
            doubt={doubts.get(t.trial)} onPlay={play}
          />
        ))}
      </div>
    </main>
  );
}

/** Doubts that ears can settle. */
const HEARD = new Set(["early", "late", "unlike", "clipped", "noise", "short", "long"]);
