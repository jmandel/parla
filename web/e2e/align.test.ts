// Aligning a text in the built site: nothing of it is loaded before it is used, and afterwards it works offline.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { writeServiceWorker } from "../scripts/service-worker";
import type { Engine } from "../src/engine/types";
import type { alignDownload as AlignDownload, AlignProgress } from "../src/engine/align";
import { DIST, launch, open, serve, settled } from "./harness";

declare const engine: Engine;
declare const alignDownload: typeof AlignDownload;

let browser: Browser;
/** The site with one more page, made in the same way, which has the engine as a global variable. */
let folder: string;
beforeAll(async () => {
  folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
  await cp(DIST, folder, { recursive: true });
  const define = { "process.env.NODE_ENV": '"production"' };
  const page = await Bun.build({ entrypoints: [`${import.meta.dir}/align-page.ts`], outdir: folder, publicPath: "./", define });
  const script = page.outputs.find((o) => o.kind === "entry-point")!.path.split("/").at(-1);
  await Bun.write(join(folder, "align.html"), `<!doctype html><link rel="icon" href="data:," /><script type="module" src="./${script}"></script>`);
  await writeServiceWorker(folder);
  browser = await launch();
}, 60_000);
afterAll(async () => {
  await browser?.close();
  await rm(folder, { recursive: true });
});

const OURS = /\.gz$/;
const ready = (page: Page) => page.evaluate(() => navigator.serviceWorker.ready.then(() => {}));

test("opening the app and a sample loads nothing of the aligner, also not for offline use", async () => {
  const site = serve(folder);
  const { page } = await open(browser, site.app);
  await ready(page);
  await page.getByRole("button", { name: /^Sentence, woman/ }).click();
  await settled(page);
  expect(site.asked.length).toBeGreaterThan(5);
  expect(site.asked.filter((u) => OURS.test(u))).toEqual([]);
  const kept = await page.evaluate(async () => (await (await caches.open("parla")).keys()).map((r) => r.url));
  expect(kept.length).toBeGreaterThan(5);
  expect(kept.filter((u) => /\.gz/.test(u))).toEqual([]);
  site.stop();
}, 40_000);

const align = (page: Page) =>
  page.evaluate(async () => {
    const wave = await (await fetch("./samples/sentence_woman.wav")).arrayBuffer();
    const { id, duration } = await engine.open(wave);
    const steps: AlignProgress[] = [];
    const before = await alignDownload();
    const { words } = await engine.align(id, 0, duration, "They were following the shore of a lake.", { progress: (p) => steps.push(p) });
    return { before, after: await alignDownload(), last: steps.filter((s) => s.step === "download").at(-1), words: words.intervals };
  });

test("the first use loads each file once; the next visit, without a connection, loads nothing", async () => {
  const site = serve(folder);
  const { page, problems } = await open(browser, `${site.url}align.html`);
  await ready(page);
  const first = await align(page);
  const files = site.asked.filter((u) => OURS.test(u));
  expect(files.length).toBe(5);
  expect(new Set(files).size).toBe(5);
  expect(first.before).toBe(await sent(files));
  expect(first.last).toEqual({ step: "download", loaded: first.before, total: first.before });
  expect(first.after).toBe(0);
  // From parity/expected/align/shore_woman.txt.
  expect(first.words.map((w) => w.text)).toEqual(["They", "were", "following", "the", "shore", "of a", "lake."]);
  expect(first.words[0]!.end).toBe(0.2933281250000003);
  await page.waitForFunction(async () => (await (await caches.open("parla")).keys()).filter((r) => /\.gz/.test(r.url)).length === 5, undefined, { timeout: 5000 });
  expect(problems).toEqual([]);

  site.stop();
  await page.reload();
  const again = await align(page);
  expect(again.before).toBe(0);
  expect(again.words).toEqual(first.words);
}, 60_000);

const sent = async (names: string[]) => (await Promise.all(names.map(async (n) => Bun.file(join(folder, n)).size))).reduce((a, b) => a + b, 0);

test("without a connection the first use says what to do", async () => {
  const site = serve(folder);
  const { page } = await open(browser, `${site.url}align.html`);
  await ready(page);
  site.stop();
  await page.reload();
  const message = await page.evaluate(async () => {
    const wave = await (await fetch("./samples/sentence_woman.wav")).arrayBuffer();
    const { id } = await engine.open(wave);
    return engine.align(id, 0, 1, "lake").then(() => "no error", (e: Error) => e.message);
  });
  expect(message).toContain("Check the connection");
}, 40_000);
