// Finding the words in the built site: nothing of it is loaded before it is used, and afterwards it works offline.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { writeServiceWorker } from "../scripts/service-worker";
import type { Engine } from "../src/engine/types";
import type { transcribeDownload as TranscribeDownload, TranscribeProgress } from "../src/engine/transcribe";
import { DIST, launch, open, serve } from "./harness";

declare const engine: Engine;
declare const transcribeDownload: typeof TranscribeDownload;

let browser: Browser;
let folder: string;
beforeAll(async () => {
  folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
  await cp(DIST, folder, { recursive: true });
  const define = { "process.env.NODE_ENV": '"production"' };
  const page = await Bun.build({ entrypoints: [`${import.meta.dir}/align-page.ts`], outdir: folder, publicPath: "./", define });
  const script = page.outputs.find((o) => o.kind === "entry-point")!.path.split("/").at(-1);
  await Bun.write(join(folder, "words.html"), `<!doctype html><link rel="icon" href="data:," /><script type="module" src="./${script}"></script>`);
  await writeServiceWorker(folder);
  browser = await launch();
}, 60_000);
afterAll(async () => {
  await browser?.close();
  await rm(folder, { recursive: true });
});

const ready = (page: Page) => page.evaluate(() => navigator.serviceWorker.ready.then(() => {}));
const transcribe = (page: Page, sample: string) =>
  page.evaluate(async (sample) => {
    const { id, duration } = await engine.open(await (await fetch(`./samples/${sample}.wav`)).arrayBuffer());
    const steps: TranscribeProgress[] = [];
    const before = await transcribeDownload();
    const start = performance.now();
    const found = await engine.transcribe(id, 0, duration, { progress: (p) => steps.push(p) });
    return { ...found, duration, before, after: await transcribeDownload(), ms: performance.now() - start, download: steps.filter((s) => s.step === "download").at(-1), last: steps.at(-1) };
  }, sample);

test("the words of a sample; the next visit works without a connection", async () => {
  const site = serve(folder);
  const { page, problems } = await open(browser, `${site.url}words.html`);
  await ready(page);
  expect(site.asked.filter((u) => /\.gz$/.test(u))).toEqual([]);
  const first = await transcribe(page, "sentence_woman");
  console.log(`first use ${Math.round(first.ms)} ms`, first.text);
  expect(first.text).toBe("They were following the shore of a lake.");
  expect(first.words.map((w) => w.text).join(" ")).toBe(first.text);
  expect(first.words.every((w, i) => w.end > w.start && w.start >= (first.words[i - 1]?.end ?? 0) && w.end <= first.duration)).toBe(true);
  expect(first.before).toBeGreaterThan(30e6);
  expect(first.download).toEqual({ step: "download", loaded: first.before, total: first.before });
  expect(first.last).toEqual({ step: "transcribe", done: 1 });
  expect(first.after).toBe(0);
  const files = site.asked.filter((u) => /\.gz$/.test(u));
  expect(new Set(files).size).toBe(4);
  expect(files.length).toBe(4);
  await page.waitForFunction(async () => (await (await caches.open("parla")).keys()).filter((r) => /\.gz/.test(r.url)).length === 4, undefined, { timeout: 20_000 });
  const second = await transcribe(page, "sentence_man");
  console.log(`second use ${Math.round(second.ms)} ms`, second.text);
  expect(problems).toEqual([]);

  site.stop();
  await page.reload();
  const again = await transcribe(page, "sentence_woman");
  expect(again.before).toBe(0);
  expect(again.words).toEqual(first.words);
}, 90_000);

test("a part, stopping, and silence", async () => {
  const site = serve(folder);
  const { page } = await open(browser, `${site.url}words.html`);
  await ready(page);
  const result = await page.evaluate(async () => {
    const { id, duration } = await engine.open(await (await fetch("./samples/sentence_woman.wav")).arrayBuffer());
    const part = await engine.transcribe(id, 0.5, duration);
    const stop = new AbortController();
    const stopped = engine.transcribe(id, 0, duration, { signal: stop.signal, progress: (p) => p.step === "transcribe" && stop.abort() }).then(() => "finished", (e: Error) => e.name);
    const name = await stopped;
    const after = await engine.transcribe(id, 0, duration);
    const silence = await engine.openSamples([new Float32Array(16000)], 16000);
    return { part, name, after: after.text, silence: await engine.transcribe(silence.id, 0, 1) };
  });
  expect(result.part.words[0]!.start).toBeGreaterThanOrEqual(0.5);
  expect(result.part.text).toEndWith("shore of a lake.");
  expect(result.name).toBe("SupersededError");
  expect(result.after).toBe("They were following the shore of a lake.");
  expect(result.silence).toEqual({ text: "", words: [] });
}, 60_000);
