// Speed of the engine in Chromium on 60 s of speech at 44.1 kHz; the targets are in docs/SPEC.md, "Speed".
// Usage: web/scripts/build-wasm.sh && bun web/scripts/bench.ts [pool sizes, e.g. 1 4 8, "core" for one thread only,
// or "timeline" and a pool size for what each worker did when]
// "Reference" is the time of a fixed computation on as many threads; compare it when the machine is busy with other things.
// Set CHROMIUM if it is not at /usr/bin/chromium.
import { chromium } from "playwright-core";
import { mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";

const here = import.meta.dir;
const out = await mkdtemp(join(here, "../node_modules/.bench-"));
const page = '<!doctype html><title>bench</title><script type="module" src="./page.ts"></script>';
await Bun.write(join(here, "bench/index.html"), page);

/** The recording repeated to 60 s, or MINUTES (from the environment) to see what long ones need. */
async function speech(): Promise<Uint8Array> {
  const source = new Uint8Array(await Bun.file(join(here, "../../parity/audio/sentence_male.wav")).arrayBuffer());
  const samples = source.subarray(44);
  const size = Math.round(60 * Number(process.env.MINUTES ?? 1) * 44100) * 2;
  const wav = new Uint8Array(44 + size);
  for (let at = 44; at < wav.length; at += samples.length) wav.set(samples.subarray(0, wav.length - at), at);
  wav.set(source.subarray(0, 44));
  const view = new DataView(wav.buffer);
  view.setUint32(4, 36 + size, true);
  view.setUint32(40, size, true);
  return wav;
}

const TARGETS: Record<string, number> = {
  "Engine ready": 500,
  Waveform: 200,
  "Spectrogram, all of it": 300,
  "Pitch, formants and intensity": 700,
  "Voice report": 1000,
  Harmonicity: 1000,
  CPPS: 2000,
  "Changed pitch floor": 500,
  "Changed formant ceiling": 500,
  "New selection of 1 s": 50,
};
const ONE_CORE: Record<string, number> = {
  "Pitch, filtered ac": 350,
  "Pitch, filtered cc": 600,
  Formants: 600,
  "Harmonicity, cc": 700,
  "Harmonicity, ac": 1200,
  CPPS: 2500,
  Intensity: 80,
  Spectrogram: 150,
};

/** Calls in order of time, consecutive ones of the same kind as one line, and how busy every worker was. */
function timeline(times: Record<string, number>, traces: { worker: string; what: string; start: number; end: number }[]) {
  const until = {
    "until pitch, formants and intensity": times["Pitch, formants and intensity"]!,
    "until voice": times["Voice report"]!,
    "until CPPS": times.CPPS!,
  };
  const workers = [...new Set(traces.map((t) => t.worker))].sort();
  for (const worker of workers) {
    const calls = traces.filter((t) => t.worker === worker).sort((a, b) => a.start - b.start);
    const share = Object.entries(until).map(([name, end]) => {
      const busy = calls.reduce((sum, t) => sum + Math.max(0, Math.min(t.end, end) - t.start), 0);
      return `${((100 * busy) / end).toFixed(0)}% ${name}`;
    });
    console.log(`\n${worker}: busy ${share.join(", ")}`);
    const lines: { what: string; n: number; busy: number; start: number; end: number }[] = [];
    for (const { what, start, end } of calls) {
      const last = lines.at(-1);
      if (last?.what === what) Object.assign(last, { n: last.n + 1, busy: last.busy + end - start, end });
      else lines.push({ what, n: 1, busy: end - start, start, end });
    }
    for (const l of lines) {
      if (l.busy < 1) continue;
      console.log(`  ${l.start.toFixed(0).padStart(5)} to ${l.end.toFixed(0).padStart(5)}  ${l.busy.toFixed(0).padStart(4)} ms  ${l.what}${l.n > 1 ? ` (${l.n})` : ""}`);
    }
  }
  console.log();
  for (const [name, ms] of Object.entries(times).sort((a, b) => a[1] - b[1])) console.log(name.padEnd(38) + ms.toFixed(0).padStart(7));
}

try {
  const built = await Bun.build({ entrypoints: [join(here, "bench/index.html")], outdir: out, minify: true });
  if (!built.success) throw new AggregateError(built.logs);
  await Bun.write(join(out, "speech.wav"), await speech());
  using server = Bun.serve({
    port: 0,
    async fetch(request) {
      const { pathname } = new URL(request.url);
      const file = Bun.file(join(out, pathname === "/" ? "index.html" : pathname));
      return (await file.exists()) ? new Response(file) : new Response(null, { status: 404 });
    },
  });
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM ?? "/usr/bin/chromium" });
  const run = async (query: string) => {
    const tab = await browser.newPage();
    await tab.goto(`${server.url}?${query}`);
    await tab.waitForFunction(() => document.title === "done", null, { timeout: 900_000 });
    const result = JSON.parse((await tab.textContent("body"))!);
    await tab.close();
    if (result.failed) throw new Error(result.failed);
    return result;
  };
  /** The smallest of three runs for every line. */
  const best = async (query: string) => {
    const runs = [await run(query), await run(query), await run(query)];
    return Object.fromEntries(Object.keys(runs[0]!).map((k) => [k, Math.min(...runs.map((r) => r[k] ?? Infinity))]));
  };
  const print = (title: string, names: string[], columns: Record<string, number>[], targets: Record<string, number>) => {
    console.log(`\n${title}`);
    for (const name of names) {
      const cells = columns.map((c) => (c[name] === undefined ? "–" : c[name].toFixed(0)).padStart(9)).join("");
      console.log(name.padEnd(38) + cells + String(targets[name] ?? "").padStart(9));
    }
  };

  if (process.argv[2] === "timeline") {
    const { times, traces } = await run(`timeline&workers=${process.argv[3] ?? 4}`);
    timeline(times, traces);
    process.exit();
  }

  const core = await run("mode=core");
  print(`One thread, computing only (ms)${"target".padStart(25)}`, Object.keys(core), [core], ONE_CORE);

  const wanted = process.argv.slice(2);
  const pools = wanted[0] === "core" ? [] : wanted.length ? wanted : ["1", ""];
  const seen: Record<string, number>[] = [];
  for (const workers of pools) seen.push(await best(workers ? `workers=${workers}` : ""));
  const names = [...new Set(seen.flatMap((s) => Object.keys(s)))];
  const heads = pools.map((p) => (p ? `pool of ${p}` : "default").padStart(9)).join("");
  if (pools.length) print(`${"From opening the file (ms)".padEnd(38)}${heads}   target`, names, seen, TARGETS);
  await browser.close();
} finally {
  await rm(out, { recursive: true, force: true });
  await rm(join(here, "bench/index.html"), { force: true });
}
