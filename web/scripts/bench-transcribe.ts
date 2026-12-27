// How long finding the words takes in the built site, in Chromium.   Usage: bun run build && bun scripts/bench-transcribe.ts [seconds...]
import { cp, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import { DIST, launch, open, serve } from "../e2e/harness";
import type { Engine } from "../src/engine/types";

declare const engine: Engine;
const lengths = process.argv.slice(2).map(Number);
const folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
await cp(DIST, folder, { recursive: true });
const built = await Bun.build({ entrypoints: [join(import.meta.dir, "../e2e/align-page.ts")], outdir: folder, publicPath: "./", define: { "process.env.NODE_ENV": '"production"' } });
const script = built.outputs.find((o) => o.kind === "entry-point")!.path.split("/").at(-1);
await Bun.write(join(folder, "words.html"), `<!doctype html><script type="module" src="./${script}"></script>`);
const site = serve(folder);
const browser = await launch();
const { page } = await open(browser, `${site.url}words.html`);
for (const seconds of lengths.length ? lengths : [2, 10, 30, 120]) {
  const result = await page.evaluate(async (seconds) => {
    const context = new OfflineAudioContext(1, 1, 44100);
    const read = async (name: string) => (await context.decodeAudioData(await (await fetch(`./samples/${name}.wav`)).arrayBuffer())).getChannelData(0);
    const parts = [await read("sentence_woman"), await read("sentence_man")];
    const samples = new Float32Array(seconds * 44100);
    for (let at = 0, k = 0; at < samples.length; at += parts[k++ % 2]!.length) samples.set(parts[k % 2]!.subarray(0, samples.length - at), at);
    const { id } = await engine.openSamples([samples], 44100);
    const ms: number[] = [];
    let words = 0;
    for (let k = 0; k < 3; k++) {
      const start = performance.now();
      words = (await engine.transcribe(id, 0, seconds)).words.length;
      ms.push(Math.round(performance.now() - start));
    }
    return { ms, words };
  }, seconds);
  console.log(`${seconds} s: ${result.ms.join(", ")} ms, ${result.words} words`);
}
await browser.close();
site.stop();
await rm(folder, { recursive: true });
