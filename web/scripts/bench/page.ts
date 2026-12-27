// Runs in the browser for ../bench.ts, which passes the options in the address and reads the result.
import { Client } from "../../src/engine/client";
import type { Trace } from "../../src/engine/host";
import init, { Engine as Wasm } from "../../src/engine/pkg/praatrs_wasm.js";
import wasmUrl from "../../src/engine/pkg/praatrs_wasm_bg.wasm" with { type: "file" };
import type { Settings } from "../../src/engine/types";

const options = new URLSearchParams(location.search);
const times: Record<string, number> = {};
/** What the workers did from the opening of the file to the last result. */
const traces: Trace[] = [];

/** A fixed computation that has nothing to do with the engine. */
const REFERENCE = `
  let x = 1;
  const once = () => { const t = performance.now(); for (let i = 0; i < 4e6; i++) x = Math.sqrt(x * 1.0000001 + i); return performance.now() - t; };
  onmessage = () => { const all = Array.from({ length: 9 }, once).sort((a, b) => a - b); postMessage(all[4]); };`;

/** How long the reference takes when that many threads do it at the same time. */
async function reference(threads: number): Promise<number> {
  const url = URL.createObjectURL(new Blob([REFERENCE], { type: "text/javascript" }));
  const times = Array.from({ length: threads }, () => {
    const worker = new Worker(url);
    return new Promise<number>((resolve) => {
      worker.onmessage = (e) => (resolve(e.data), worker.terminate());
      worker.postMessage(null);
    });
  });
  return (await Promise.all(times)).reduce((a, b) => a + b, 0) / threads;
}

async function best(name: string, repeats: number, run: () => Promise<number> | number): Promise<void> {
  for (let i = 0; i < repeats; i++) times[name] = Math.min(times[name] ?? Infinity, await run());
}

/** Computing time on this thread, without workers and with nothing remembered. */
async function oneCore(wav: ArrayBuffer): Promise<void> {
  await init({ module_or_path: new URL(wasmUrl, document.baseURI).href });
  const engine = new Wasm();
  const d = engine.defaults();
  /** All steps of an analysis in one go. */
  const whole = (analysis: string, settings: unknown) => {
    let stage = engine.start(1, 1, analysis, settings, 0, 60, false);
    while (stage) stage = engine.finish(1, [engine.compute(stage.kind, engine.job(1, 0, stage.frames))]);
  };
  const analyses: Record<string, () => unknown> = {
    "Open and decode WAV": () => engine.open(2, new Uint8Array(wav)),
    "Pitch, filtered ac": () => engine.pitch(1, d.pitch.filteredAc),
    "Pitch, raw ac": () => engine.pitch(1, d.pitch.rawAc),
    "Pitch, filtered cc": () => engine.pitch(1, d.pitch.filteredCc),
    "Pitch, raw cc": () => engine.pitch(1, d.pitch.rawCc),
    Formants: () => engine.formants(1, d.formant),
    "Harmonicity, cc": () => whole("harmonicity", d.harmonicity),
    "Harmonicity, ac": () => whole("harmonicity", { ...d.harmonicity, crossCorrelation: false, periodsPerWindow: 4.5 }),
    "Voice, raw cc and pulses": () => whole("voice", d.voice),
    CPPS: () => whole("cpps", d.cpps),
    Intensity: () => engine.intensity(1, d.intensity),
    Spectrogram: () => {
      const { time } = engine.spectrogramPlan(1, d.spectrogram, 0, 60);
      engine.spectrogramPart(1, d.spectrogram, 0, time.nx);
    },
  };
  for (const [name, run] of Object.entries(analyses)) {
    await best(name, name === "CPPS" ? 2 : 3, () => {
      engine.open(1, new Uint8Array(wav)); // forgets the results
      const start = performance.now();
      run();
      return performance.now() - start;
    });
  }
}

/** What the user sees: everything is asked for at once, as when a file is opened. */
async function asSeen(wav: ArrayBuffer, workers: number | undefined): Promise<void> {
  let opening = Infinity;
  let tracing = true;
  const engine = new Client(workers, (t) => {
    if (tracing && t.start >= opening) traces.push({ ...t, start: t.start - opening, end: t.end - opening });
  });
  const start = performance.now();
  const since = () => performance.now() - start;
  const note = (name: string) => () => void (times[name] = since());
  const d = await engine.defaults();
  note("Engine ready")();
  const settings: Settings = { ...d, pitch: d.pitch.filteredAc };
  opening = performance.now();
  const { id, duration } = await engine.open(wav.slice(0));
  const fromOpening = (name: string) => () => void (times[name] = since() - times["Engine ready"]!);
  const peaks = engine.peaks(id, 0, 0, duration, 1600).then(fromOpening("Waveform"));
  const spectrogram = engine.spectrogram(id, d.spectrogram, 0, duration).then(fromOpening("Spectrogram, all of it"));
  const layers = Promise.all([
    engine.pitch(id, settings.pitch).then(fromOpening("Pitch")),
    engine.formants(id, settings.formant).then(fromOpening("Formants")),
    engine.intensity(id, settings.intensity).then(fromOpening("Intensity")),
  ]).then(fromOpening("Pitch, formants and intensity"));
  const measured = engine
    .measure(id, settings, 0, duration, "main", (m) => {
      if (!times.Measurements) fromOpening("Measurements")();
      if (!m.pending.includes("harmonicity") && !times.Harmonicity) fromOpening("Harmonicity")();
      if (!m.pending.includes("voice") && !times["Voice report"]) fromOpening("Voice report")();
    })
    .then(fromOpening("CPPS"));

  let worst = 0;
  let drawing = true;
  const scrolling = (async () => {
    await spectrogram;
    if (options.has("timeline")) return;
    for (let from = 0; drawing; from = (from + 3) % 55) {
      const t = performance.now();
      await Promise.all([engine.peaks(id, 0, from, from + 5, 1600, "x"), engine.spectrogram(id, d.spectrogram, from, from + 1, "x")]);
      worst = Math.max(worst, performance.now() - t);
      await new Promise((r) => setTimeout(r, 16));
    }
  })();
  await Promise.all([peaks, spectrogram, layers, measured]);
  drawing = false;
  tracing = false;
  await scrolling;
  times["Slowest drawing during the analyses"] = worst;

  const changed = async (name: string, run: () => Promise<unknown>) => {
    const t = performance.now();
    await run();
    times[name] = performance.now() - t;
  };
  await changed("Changed pitch floor", () => engine.pitch(id, { ...settings.pitch, floor: 60 }));
  await changed("Changed formant ceiling", () => engine.formants(id, { ...settings.formant, ceiling: 5000 }));
  await changed("New selection of 1 s", () => engine.measure(id, settings, 10, 11));
  const memory = await engine.memory();
  for (const [name, bytes] of Object.entries(memory)) times[`Memory, ${name} (MB)`] = bytes / 2 ** 20;
  engine.terminate();
}

const wav = await (await fetch("speech.wav")).arrayBuffer();
const workers = options.get("workers");
try {
  const threads = options.get("mode") === "core" ? 1 : Number(workers ?? Math.min(8, navigator.hardwareConcurrency - 1));
  const before = await reference(threads);
  if (options.get("mode") === "core") await oneCore(wav);
  else await asSeen(wav, workers === null ? undefined : Number(workers));
  times.Reference = Math.min(before, await reference(threads));
  document.body.textContent = JSON.stringify(options.has("timeline") ? { times, traces } : times);
} catch (e) {
  document.body.textContent = JSON.stringify({ failed: String(e) });
}
document.title = "done";
