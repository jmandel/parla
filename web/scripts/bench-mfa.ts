// How long aligning takes in the built site, in Chromium, by Praat's method and by MFA's, and how much memory MFA's takes.
// Usage: bun run build && bun scripts/bench-mfa.ts [seconds...]
import { cp, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import { DIST, launch, open, serve } from "../e2e/harness";
import { Alignments } from "../src/engine/mfa/aligner";
import { initSync } from "../src/engine/mfa/pkg/parla_mfa.js";
import type { Engine } from "../src/engine/types";

declare const engine: Engine;
const lengths = process.argv.slice(2).map(Number);
const TEXT = "They were following the shore of a lake. ";
/** The two sentences last 4.2 s with the silence around them. */
const textOf = (seconds: number) => TEXT.repeat(Math.max(1, Math.floor((seconds / 4.2) * 2)));
const folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
await cp(DIST, folder, { recursive: true });
const built = await Bun.build({ entrypoints: [join(import.meta.dir, "../e2e/align-page.ts")], outdir: folder, publicPath: "./", define: { "process.env.NODE_ENV": '"production"' } });
const script = built.outputs.find((o) => o.kind === "entry-point")!.path.split("/").at(-1);
await Bun.write(join(folder, "words.html"), `<!doctype html><script type="module" src="./${script}"></script>`);
const site = serve(folder);
const browser = await launch();
const { page } = await open(browser, `${site.url}words.html`);
let samples = new Float32Array();

const load = async (name: string) => Bun.gunzipSync(await Bun.file(`${import.meta.dir}/../src/engine/${name}.gz`).bytes());
const module = async (name: string) => new WebAssembly.Module(await load(name));
const program = await module("mfa/pkg/parla_mfa.wasm");
const { memory } = initSync({ module: program });
const voice = [await load("align/pkg/common.data"), await load("align/pkg/en.data")];
const native = new Alignments(program, await load("mfa/pkg/model.data"), await load("mfa/pkg/dictionary.data"), await module("align/pkg/espeak.wasm"), voice);
const megabytes = () => Math.round(memory.buffer.byteLength / 1e6);
console.log(`memory with the model: ${megabytes()} MB`);

for (const seconds of lengths.length ? lengths : [2, 10, 30, 120]) {
  const text = textOf(seconds);
  const result = await page.evaluate(
    async ([seconds, text]) => {
      const context = new OfflineAudioContext(1, 1, 16000);
      const read = async (name: string) => (await context.decodeAudioData(await (await fetch(`./samples/${name}.wav`)).arrayBuffer())).getChannelData(0);
      const parts = [await read("sentence_woman"), await read("sentence_man")];
      const samples = new Float32Array(seconds * 16000);
      for (let at = 0, k = 0; at < samples.length; at += parts[k++ % 2]!.length) samples.set(parts[k % 2]!.subarray(0, samples.length - at), at);
      const { id } = await engine.openSamples([samples], 16000);
      const times = async (run: () => Promise<unknown>) => {
        const ms: number[] = [];
        for (let k = 0; k < 4; k++) {
          const start = performance.now();
          await run();
          ms.push(Math.round(performance.now() - start));
        }
        return ms;
      };
      const mfa = await times(() => engine.alignMfa(id, 0, seconds, text));
      const other = await times(() => engine.alignMfa(id, 0, seconds, text.split(" ").reverse().join(" ")));
      const praat = seconds <= 60 ? await times(() => engine.align(id, 0, seconds, text)) : [];
      return { mfa, other, praat, samples: Array.from(samples) };
    },
    [seconds, text] as const,
  );
  samples = new Float32Array(result.samples);
  native.align({ samples, from: 0, to: seconds, text });
  const right = megabytes();
  native.align({ samples, from: 0, to: seconds, text: text.split(" ").reverse().join(" ") });
  console.log(`${seconds} s: MFA ${result.mfa.join(", ")} ms; with a wrong text ${result.other.join(", ")} ms; Praat's method ${result.praat.join(", ")} ms; memory ${right}, wrong text ${megabytes()} MB`);
}
await browser.close();
site.stop();
await rm(folder, { recursive: true });
