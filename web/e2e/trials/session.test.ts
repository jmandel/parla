// The whole example session on the real engine, by keyboard from opening to saving, with every action counted.
// Run `bun run build` first. SESSION=<zip> takes another session.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { join } from "node:path";
import type { Browser } from "playwright-core";
import type { SessionFolder } from "../../src/files/types";
import { makeZip } from "../../src/files/testing";
import { zipFolder } from "../../src/files/zip";
import type { LogEntry, Settings } from "../../src/trials/engine/types";
import { AUDIO, launch, open, openFiles, serve } from "../harness";
import { type Session, manualActions } from "./manual";

const ZIP = process.env.SESSION ?? join(import.meta.dir, "../../samples/session.zip");
let browser: Browser;
let site: ReturnType<typeof serve>;
let folder: SessionFolder;
beforeAll(async () => {
  if (!existsSync(ZIP)) throw new Error(`${ZIP} is missing`);
  site = serve();
  browser = await launch();
  folder = await zipFolder(Bun.file(ZIP), ZIP);
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site?.stop();
});

/** Listening is tested with a clock that runs this many times as fast; no sound comes out. */
const FAST = 4;
const fastClock = (speed: number) => {
  const now = () => (performance.now() / 1000) * speed;
  class Context {
    outputLatency = 0;
    baseLatency = 0;
    destination = {};
    get currentTime() {
      return now();
    }
    async resume() {}
    createBuffer(_: number, length: number, rate: number) {
      return { duration: length / rate, copyToChannel() {} };
    }
  }
  class Source {
    onended: (() => void) | null = null;
    #timer = 0;
    #length: number;
    constructor(_: Context, options: { buffer: { duration: number } }) {
      this.#length = options.buffer.duration;
    }
    connect() {}
    start() {
      this.#timer = window.setTimeout(() => this.onended?.(), (this.#length * 1000) / speed);
    }
    stop() {
      clearTimeout(this.#timer);
    }
  }
  Object.assign(globalThis, { AudioContext: Context, AudioBufferSourceNode: Source });
};

async function plantedOnes(): Promise<{ trial: number; exclude: boolean; f1?: number; f2?: number }[]> {
  const file = (await folder.list()).find((f) => f.path.endsWith("simulated.json"));
  if (!file) return [];
  return JSON.parse(await (await folder.read(file.path)).text()).trials ?? [];
}

test("the example session, by keyboard only", async () => {
  const bytes = Buffer.from(await Bun.file(ZIP).arrayBuffer());
  const { page, problems } = await open(browser, `${site.url}about.html`, { viewport: { width: 1360, height: 768 } });
  await page.addInitScript(fastClock, FAST);
  await page.route("**/samples/session.zip", (r) => r.fulfill({ body: bytes, contentType: "application/zip" }));
  await page.goto(`${site.url}trials.html`);
  const counts: Record<string, number> = {};
  let part = "open";
  const press = async (key: string) => {
    counts[part] = (counts[part] ?? 0) + 1;
    await page.keyboard.press(key);
  };

  // Opening: Tab to "Example session", Enter.
  await page.getByRole("button", { name: "Example session" }).waitFor();
  for (let i = 0; i < 10 && (await page.evaluate(() => document.activeElement?.textContent)) !== "Example session"; i++) await press("Tab");
  await press("Enter");
  await page.waitForSelector(".steps", { timeout: 20_000 });
  const total = await page.locator(".cell").count();
  await page.waitForFunction(() => !document.querySelector(".analysing"), null, { timeout: 60_000 });

  // Listening: the listener hears which words were wrong or cut off (here from the list of what was planted) and presses B after 0.4 s.
  part = "listen";
  const wrong = (await plantedOnes()).filter((p) => p.exclude).map((p) => p.trial);
  await page.waitForSelector(".cell svg path[d^=M]", { state: "attached" });
  await press("Space");
  for (const t of wrong) {
    await page.waitForFunction((t) => document.querySelector(".cell.now")?.getAttribute("data-trial") === String(t), t, { timeout: 120_000, polling: 10 });
    await page.waitForTimeout(400 / FAST);
    await press("b");
  }
  await page.waitForSelector('button:has-text("All heard")', { timeout: 120_000 });
  const marked = await page.locator(".cell.bad").evaluateAll((l) => l.map((c) => Number(c.getAttribute("data-trial"))));
  expect(marked).toEqual(wrong);
  await press("Enter");

  part = "LPC order";
  const vowels = await page.locator(".steps .step", { hasText: "LPC order" }).locator(".count").innerText().then((t) => Number(t.split("/")[1]));
  for (let i = 0; i < vowels; i++) {
    await page.waitForSelector("main.order .bar .primary:not(:disabled)");
    await press("Enter");
  }

  // Checking: a fix for all with one cause if there is one, else the first fix if it makes the trial like the others, else what the blue button says.
  part = "check";
  let [visits, slowest] = [0, 0];
  const groups = new Set<string>();
  for (; visits < total + 20; visits++) {
    await page.waitForSelector("main.check .picture, .message button.primary");
    if (!(await page.locator("main.check .picture").count())) break;
    const heading = await page.locator("main .bar h2").innerText();
    const since = performance.now();
    await page.waitForSelector(".fixes:not(:has-text('Computing'))", { timeout: 20_000 });
    slowest = Math.max(slowest, performance.now() - since);
    const offer = (await page.locator('.provisional button:has-text("Suggested edges"), .reasons button:has-text("One fix for")').allInnerTexts())[0]?.replace(/\d+/g, "#");
    if (offer && !groups.has(offer)) {
      groups.add(offer);
      await press("g");
      await page.waitForSelector(".many .fix");
      await press("Enter");
      await page.waitForSelector(".many", { state: "detached" });
      continue;
    }
    const first = await page.evaluate(() => document.querySelectorAll(".fix")[1]?.getAttribute("title"));
    if (first && /as in the other trials/i.test(first)) await press("1");
    else if ((await page.locator("main.check > .bar .primary").innerText()).startsWith("Choose")) await press("Enter");
    await press("Enter");
    await page.waitForFunction((h) => document.querySelector("main .bar h2")?.textContent !== h, heading, { timeout: 5000 });
  }
  expect(await page.locator(".steps .step", { hasText: "Check" }).locator(".count").innerText()).toBe("0 left");
  await press("Enter");

  part = "save";
  await page.waitForSelector(".overview-step");
  await press("Enter");
  await page.waitForSelector(".save");
  const waiting = page.waitForEvent("download", { timeout: 60_000 });
  await press("Enter");
  const result = await zipFolder(Bun.file((await (await waiting).path())!), "results.zip");
  const read = async (path: string) => (await result.read(path)).text();
  const paths = (await result.list()).map((f) => f.path);
  expect(paths.filter((p) => /^trials\/\d+\.mat$/.test(p))).toHaveLength(total);
  for (const p of ["wave_viewer_params.mat", "dataVals.mat", "trials.csv", "decisions.json"]) expect(paths).toContain(p);
  const { settings, log } = JSON.parse(await read("decisions.json")) as { settings: Settings; log: LogEntry[] };
  const bad = Object.entries(settings.trials).filter(([, s]) => s.bad).map(([t]) => Number(t));
  expect(bad).toEqual(wrong);
  expect(new Set(log.flatMap((e) => (e.action === "marked as bad" ? [e.trial] : [])))).toEqual(new Set(wrong));
  expect(problems.filter((p) => !p.includes("ERR_ABORTED"))).toEqual([]);

  // Afterwards the errors that were planted can be compared with these decisions.
  if (wrong.length) {
    await page.getByRole("button", { name: "Compare" }).click();
    const rows = page.locator("section", { hasText: "Planted errors" }).locator("th");
    await rows.first().waitFor();
    console.log((await rows.allInnerTexts()).join("; "));
    expect((await rows.allInnerTexts()).at(-1)).toBe("Marked as bad without a planted reason: 0");
  }

  // The same decisions by the procedure in the manual.
  const checks = (await read("trials.csv")).trim().split("\n").slice(1).map((l) => l.split(",").at(-1)!.trim()).filter((c) => c && c !== "bad");
  // Edges that one decision set for a whole vowel are left out, in favour of the manual: by hand each takes twelve actions.
  const together = new Set(log.flatMap((e) => (e.suggestion?.includes("Set the edges") ? [e.trial!] : [])));
  const own = Object.entries(settings.trials).filter(([t, s]) => !s.bad && !together.has(Number(t))).map(([, s]) => s);
  const session: Session = {
    trials: total, vowels, bad: bad.length, settings: own.filter((s) => s.preemph !== undefined || s.threshold !== undefined).length,
    edges: own.filter((s) => s.onset !== undefined).length, flagged: checks.length, kinds: new Set(checks).size,
  };
  const manual = manualActions(session);
  const sum = (l: number[]) => l.reduce((a, b) => a + b, 0);
  console.log(JSON.stringify({ session, here: { ...counts, total: sum(Object.values(counts)) }, manual: { ...Object.fromEntries(manual.map((m) => [m.step, m.actions])), total: sum(manual.map((m) => m.actions)) }, edgesSetTogether: together.size, visits, slowestFixesMs: Math.round(slowest) }, null, 1));
  expect(sum(Object.values(counts))).toBeLessThan(sum(manual.map((m) => m.actions)));
}, 400_000);

/** Values more than 10 % from what was synthesised, in trials that belong into the results. */
async function wrongValues(csv: string): Promise<number[]> {
  const truth = new Map((await plantedOnes()).map((p) => [p.trial, p]));
  const [head, ...rows] = csv.trim().split("\n").map((l) => l.split(","));
  const at = (name: string) => head!.indexOf(name);
  return rows.flatMap((r) => {
    const t = truth.get(Number(r[at("trial")]));
    if (!t || t.exclude || !t.f1 || !t.f2) return [];
    const off = (name: string, right: number) => !(Math.abs(Number(r[at(name)] || NaN) / right - 1) <= 0.1);
    return r[at("excluded")] === "1" || off("f1_hz", t.f1) || off("f2_hz", t.f2) ? [t.trial] : [];
  });
}

test("somebody who only presses Enter", async () => {
  const { page } = await open(browser, `${site.url}about.html`, { viewport: { width: 1280, height: 720 } });
  await page.route("**/samples/session.zip", async (r) => r.fulfill({ body: Buffer.from(await Bun.file(ZIP).arrayBuffer()), contentType: "application/zip" }));
  await page.goto(`${site.url}trials.html#sample`);
  await page.waitForSelector(".steps", { timeout: 20_000 });
  await page.waitForFunction(() => !document.querySelector(".analysing"), null, { timeout: 60_000 });
  await page.locator(".steps .step", { hasText: "LPC order" }).click();
  const actions: Record<string, number[]> = {};
  let current = "";
  for (let i = 0; i < 200; i++) {
    await page.waitForSelector("main.order .bar .primary:not(:disabled), main.check > .bar .primary:not(:disabled), .message button.primary:not(:disabled)");
    if (await page.locator(".message button.primary").count()) break;
    if (await page.locator("main.check").count()) {
      await page.waitForSelector(".fixes:not(:has-text('Computing'))");
      const heading = await page.locator("main .bar h2").innerText();
      if (heading !== current) {
        const label = await page.locator("main.check > .bar .primary > .text").evaluate((e) => e.firstChild!.textContent!);
        (actions[label] ??= []).push(Number.parseInt(heading));
      }
      current = heading;
    }
    await page.keyboard.press("Enter");
    await page.waitForTimeout(120);
  }
  await page.keyboard.press("Control+s");
  await page.waitForSelector(".save .primary:not(:disabled)");
  const waiting = page.waitForEvent("download", { timeout: 60_000 });
  await page.keyboard.press("Enter");
  const result = await zipFolder(Bun.file((await (await waiting).path())!), "results.zip");
  const wrong = await wrongValues(await (await result.read("trials.csv")).text());
  console.log(JSON.stringify({ firstAction: actions, wrong }));
  // When Enter accepted every trial with a vowel as it was, twelve values were wrong.
  if (!process.env.SESSION) expect(wrong.length).toBeLessThanOrEqual(1);
}, 200_000);

test("a vowel with the name of something in JavaScript is refused", async () => {
  const wav = await Bun.file(join(AUDIO, "voice_low.wav")).bytes();
  const path = `${import.meta.dir}/names.test.zip`;
  await Bun.write(path, makeZip([{ path: "s/a_1.wav", bytes: wav }, { path: "s/words.csv", bytes: new TextEncoder().encode("file,word,vowel\na_1.wav,had,constructor\n") }]));
  const { page, problems } = await open(browser, `${site.url}trials.html`);
  try {
    await openFiles(page, path);
    expect(await page.getByRole("alert").innerText()).toContain('"constructor" cannot be the name of a vowel');
    expect(problems).toEqual([]);
  } finally {
    await Bun.file(path).delete();
  }
}, 30_000);
