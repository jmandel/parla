// The Trials page with a stand-in engine: what keys, pointer and storage do. The real engine is in session.test.ts.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import { makeZip } from "../../src/files/testing";
import type { LogEntry, Settings } from "../../src/trials/engine/types";
import { launch, open } from "../harness";
import { mockSite, openMock } from "./site";

let browser: Browser;
let site: Awaited<ReturnType<typeof mockSite>>;
beforeAll(async () => {
  site = await mockSite();
  browser = await launch();
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site?.stop();
});

const step = (page: Page, name: string) => page.locator(".steps .step", { hasText: name }).click();
const heading = (page: Page) => page.locator("main .bar h2").innerText();
const left = async (page: Page) => Number.parseInt(await page.locator(".steps .step", { hasText: "Check" }).locator(".count").innerText());
/** The settings and the log as they would be saved. */
async function saved(page: Page): Promise<{ settings: Settings; log: LogEntry[] }> {
  await step(page, "Save");
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Save as zip" }).click();
  return Bun.file((await (await waiting).path())!).json();
}
async function acceptOrders(page: Page): Promise<void> {
  await step(page, "LPC order");
  for (let i = 0; i < 3; i++) await page.keyboard.press("Enter");
  await page.waitForSelector("main.check .picture");
}
const trialNow = async (page: Page) => Number.parseInt(await heading(page));

describe("trials", () => {
  test("a fix and Enter are one step; undo goes back to the trial", async () => {
    const { page, problems } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.locator(".steps .part", { hasText: "Jump" }).click();
    const [trial, before] = [await trialNow(page), await left(page)];
    await page.waitForSelector(".fixes .fix");
    await page.keyboard.press("1");
    await page.waitForSelector('.fix[aria-pressed="true"]:has-text("Pre-emphasis 0.4")');
    expect(await trialNow(page)).toBe(trial);
    // The other fixes keep their numbers.
    expect(await page.locator(".fix").count()).toBe(3);
    await page.keyboard.press("Enter");
    await page.waitForFunction((t) => !document.querySelector("main h2")!.textContent!.startsWith(`${t} `), trial);
    await page.waitForTimeout(100);
    expect(await left(page)).toBe(before - 1);
    await page.keyboard.press("z");
    await page.waitForTimeout(100);
    expect(await trialNow(page)).toBe(trial);
    expect(await left(page)).toBe(before);
    await page.keyboard.press("Shift+Z");
    const { settings, log } = await saved(page);
    expect(settings.trials[trial]).toEqual({ preemph: 0.4, checked: true });
    expect(Object.values(settings.vowels).map((v) => v.nlpc)).toEqual([10, 10, 10]);
    const own = log.filter((e) => e.trial === trial);
    expect(own).toHaveLength(1);
    expect(own[0]).toMatchObject({ by: "person", action: "pre-emphasis from the vowel's to 0.40, accepted" });
    expect(own[0]!.suggestion).toContain("no jump");
    expect(problems).toEqual([]);
  }, 30_000);

  test("the recommended order is in use until it is accepted; what was judged with it stays accepted", async () => {
    const { page } = await openMock(browser, site.url);
    await step(page, "Check");
    await page.waitForSelector("main.check .picture");
    await page.locator(".steps .part", { hasText: "Jump" }).click();
    expect(await page.locator(".provisional > .text").innerText()).toBe("With the recommended order 10; not accepted yet.");
    const [trial, before] = [await trialNow(page), await left(page)];
    await page.waitForSelector(".fixes .fix");
    await page.keyboard.press("a");
    await page.waitForTimeout(150);
    expect(await left(page)).toBe(before - 1);
    await step(page, "Overview");
    expect(await page.locator(".provisional > .text").innerText()).toBe("With the recommended orders EH 10, AE 10, IH 10; not accepted yet.");
    let { settings, log } = await saved(page);
    expect(settings.vowels.EH!.nlpc).toBe(10);
    expect(log.filter((e) => e.by === "software" && e.action.startsWith("used the recommended LPC order 10"))).toHaveLength(3);
    await step(page, "Overview");
    await page.locator(".provisional").getByRole("button", { name: /^Accept/ }).click();
    await page.waitForTimeout(150);
    expect(await page.locator(".provisional").count()).toBe(0);
    expect(await left(page)).toBe(before - 1);
    ({ settings, log } = await saved(page));
    expect(settings.trials[trial]).toEqual({ checked: true });
    expect(log.filter((e) => e.by === "person" && e.action === "accepted LPC order 10")).toHaveLength(3);
    // Another order draws other tracks: the trial is to be judged again.
    await page.locator(".steps .part").first().click();
    await page.keyboard.press("ArrowRight");
    const order = await page.locator("main.order .bar .primary").innerText();
    await page.keyboard.press("Enter");
    await page.waitForTimeout(150);
    expect(order).toBe("Accept order 11");
    ({ settings } = await saved(page));
    expect(settings.vowels.EH!.nlpc).toBe(11);
  }, 30_000);

  test("B marks and goes on, arrows only look, 0 takes a try back", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    const a = await trialNow(page);
    await page.keyboard.press("b");
    const b = await trialNow(page);
    expect(b).not.toBe(a);
    await page.keyboard.press("ArrowRight");
    const c = await trialNow(page);
    await page.keyboard.press("ArrowLeft");
    expect(await trialNow(page)).toBe(b);
    await page.keyboard.press("ArrowLeft");
    expect(await trialNow(page)).toBe(a);
    expect(await page.locator(".reasons").innerText()).toContain("Marked as bad");
    await page.keyboard.press("ArrowRight");
    await page.waitForSelector(".fixes .fix");
    await page.keyboard.press("1");
    await page.keyboard.press("0");
    await page.waitForTimeout(100);
    const { settings, log } = await saved(page);
    expect(settings.trials).toEqual({ [a]: { bad: true } });
    expect(log.filter((e) => e.trial === b || e.trial === c)).toEqual([]);
  }, 30_000);

  test("where no speech is found, Enter marks as bad; where it is only quiet, Enter chooses the fix first", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.locator(".steps .part", { hasText: "No speech or formants" }).click();
    const blue = page.locator("main.check > .bar .primary");
    const find = async (trial: number) => {
      for (let i = 0; i < 10; i++) await page.keyboard.press("ArrowLeft");
      for (let i = 0; i < 10 && (await trialNow(page)) !== trial; i++) await page.keyboard.press("ArrowRight");
      expect(await trialNow(page)).toBe(trial);
      await page.waitForSelector(".fixes:not(:has-text('Computing'))");
    };
    // What the pictures are scaled to: dark points in the spectrogram, and the height of the waveform.
    const ink = () => page.evaluate(() => {
      const dark = (selector: string) => {
        const c = document.querySelector<HTMLCanvasElement>(selector)!;
        const { data } = c.getContext("2d")!.getImageData(c.width / 4, 0, c.width / 2, c.height);
        return data.filter((v, i) => i % 4 === 0 && v < 128 && data[i + 3]! > 0).length / (data.length / 4);
      };
      return [dark(".wave canvas"), dark(".spectrum-track canvas")] as const;
    });
    await find(90);
    expect(await blue.innerText()).toStartWith("Choose fix 1");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector("main.check > .bar .primary")?.textContent?.startsWith("Accept fix 1"));
    expect(await trialNow(page)).toBe(90);
    await page.keyboard.press("Enter");
    expect(await trialNow(page)).not.toBe(90);
    const spoken = await ink();
    await find(45);
    expect(await blue.innerText()).toStartWith("Mark as bad");
    await page.waitForTimeout(200);
    const silent = await ink();
    expect(silent[0]).toBeLessThan(spoken[0] / 5);
    expect(silent[1]).toBeLessThan(spoken[1] / 5);
    await page.keyboard.press("Enter");
    const { settings } = await saved(page);
    expect(settings.trials[45]).toEqual({ bad: true });
    expect(settings.trials[90]).toEqual({ threshold: 0.005, checked: true });
  }, 30_000);

  test("where a fix takes the doubt away, Enter chooses it before it accepts; A accepts the trial as it is", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.locator(".steps .part", { hasText: "Jump" }).click();
    await page.waitForSelector(".fixes .fix");
    const labels = () => page.locator("main.check > .bar .button:not(.bare) > .text").evaluateAll((l) => l.map((e) => e.firstChild!.textContent));
    const places = () => page.locator("main.check > .bar .button").evaluateAll((l) => l.map((e) => e.getBoundingClientRect().left));
    const blue = page.locator("main.check > .bar .primary");
    const [first, before] = [await trialNow(page), await places()];
    expect(await labels()).toEqual(["Accept trial", "Mark as bad", "Choose fix 1"]);
    expect(await blue.innerText()).toStartWith("Choose fix 1");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector("main.check > .bar .primary")?.textContent?.startsWith("Accept fix 1"));
    expect(await trialNow(page)).toBe(first);
    expect(await places()).toEqual(before);
    await page.keyboard.press("Enter");
    const second = await trialNow(page);
    expect(second).not.toBe(first);
    await page.waitForSelector(".fixes .fix");
    await page.keyboard.press("a");
    // Nothing takes this doubt away: the trial may be right as it is.
    await page.locator(".steps .part", { hasText: "Unlike" }).click();
    await page.waitForSelector(".fixes .fix");
    expect(await blue.innerText()).toStartWith("Accept trial");
    const { settings } = await saved(page);
    expect(settings.trials).toEqual({ [first]: { preemph: 0.4, checked: true }, [second]: { checked: true } });
  }, 30_000);

  test("each trial counts once, under the reason that is shown first", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    const counts = (await page.locator('.steps .step:has-text("Check") ~ .part .count').allInnerTexts()).map(Number);
    expect(counts.reduce((a, b) => a + b)).toBe(await left(page));
  }, 30_000);

  test("an edge can be dragged and moved by keys, and the values follow", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.locator(".steps .part", { hasText: "Jump" }).click();
    const trial = await trialNow(page);
    const edge = page.getByRole("slider", { name: "Vowel offset" });
    const at = async () => Number(await edge.getAttribute("aria-valuenow"));
    const start = await at();
    const box = (await edge.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + 200);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 40, box.y + 200, { steps: 4 });
    const during = await at();
    expect(during).toBeLessThan(start - 0.01);
    const shown = page.locator(".measurements tr", { hasText: "Duration" }).locator("td").first();
    await page.waitForTimeout(100);
    const duration = Number(await shown.innerText());
    await page.mouse.up();
    await page.waitForTimeout(150);
    expect(Number(await shown.innerText())).toBe(duration);
    await edge.focus();
    await page.keyboard.press("ArrowRight");
    expect(await at()).toBeCloseTo(during + 0.003, 3);
    const { settings, log } = await saved(page);
    expect(settings.trials[trial]!.offset).toBeCloseTo(during + 0.003, 2);
    expect(log.filter((e) => e.trial === trial)).toHaveLength(1);
  }, 30_000);

  test("one decision settles all trials with the same cause", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.locator(".steps .part", { hasText: "Jump" }).click();
    const before = await left(page);
    await page.keyboard.press("g");
    const many = await page.locator(".many .fix").count();
    expect(many).toBeGreaterThan(5);
    await page.locator(".many .fix").nth(1).click();
    expect(await page.locator("main .bar .primary").innerText()).toBe(`Apply to ${many - 1} trials`);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(150);
    expect(await left(page)).toBe(before - (many - 1));
    await page.keyboard.press("z");
    await page.waitForTimeout(150);
    expect(await left(page)).toBe(before);
  }, 30_000);

  test("the page comes back to the same trial, and undo still works", async () => {
    const { page } = await openMock(browser, site.url);
    await acceptOrders(page);
    await page.keyboard.press("b");
    await page.keyboard.press("b");
    const trial = await trialNow(page);
    const n = await left(page);
    // No waiting here: a decision must be on disk at once.
    for (const url of [site.url, `${site.url}#sample`]) {
      await page.goto("about:blank");
      await page.goto(url);
      await page.waitForSelector("main.check .picture");
      await page.waitForFunction(() => !document.querySelector(".analysing"));
      expect(await trialNow(page)).toBe(trial);
      await page.waitForFunction((n) => document.querySelector(".steps")!.textContent!.includes(`${n} left`), n);
    }
    await page.keyboard.press("z");
    await page.waitForTimeout(100);
    expect(await left(page)).toBe(n + 1);
  }, 30_000);

  test("listening marks the trial that was heard, not the one that has just begun", async () => {
    const { page } = await openMock(browser, site.url);
    await page.keyboard.press("Space");
    const now = () => page.evaluate(() => Number(document.querySelector(".cell.now")?.getAttribute("data-trial") ?? 0));
    await page.waitForFunction(() => document.querySelector(".cell.now")?.getAttribute("data-trial") === "3");
    await page.keyboard.press("b");
    expect(await page.locator(".cell.bad").evaluateAll((l) => l.map((c) => c.getAttribute("data-trial")))).toEqual(["2"]);
    await page.keyboard.press("r");
    await page.waitForTimeout(150);
    expect(await now()).toBe(2);
    await page.waitForFunction(() => document.querySelector(".cell.now")?.getAttribute("data-trial") === "4");
    await page.keyboard.press("Space");
    const paused = await now();
    await page.waitForTimeout(900);
    expect(await now()).toBe(paused);
    expect(await page.locator(".cell.heard").count()).toBeGreaterThanOrEqual(3);
    await page.keyboard.press("z");
    expect(await page.locator(".cell.bad").count()).toBe(0);
  }, 30_000);

  test("conditions stay hidden until they are asked for twice, and that is on record", async () => {
    const { page } = await openMock(browser, site.url);
    for (const s of ["Listen", "LPC order", "Check", "Save", "Overview"]) {
      await step(page, s);
      await page.waitForTimeout(100);
      expect(await page.locator("body").innerText()).not.toMatch(/baseline|washout/);
    }
    await page.getByRole("button", { name: "Show conditions" }).click();
    expect(await page.locator(".legend").innerText()).not.toMatch(/baseline/);
    await page.getByRole("alertdialog").getByRole("button", { name: "Show conditions" }).click();
    await page.waitForFunction(() => document.querySelector(".legend")!.textContent!.includes("washout"));
    const { log } = await saved(page);
    expect(log.some((e) => e.action.startsWith("showed the conditions"))).toBe(true);
  }, 30_000);

  test("a loop in the vowel plane picks trials to check", async () => {
    const { page } = await openMock(browser, site.url);
    await step(page, "Overview");
    const box = (await page.locator(".scatter").first().boundingBox())!;
    // The trials whose F2 was read far too low lie at the right.
    const points = [[0.75, 0.02], [0.97, 0.02], [0.97, 0.9], [0.75, 0.9]].map(([x, y]) => [box.x + box.width * x!, box.y + box.height * y!] as const);
    await page.mouse.move(...points[0]!);
    await page.mouse.down();
    for (const p of points.slice(1)) await page.mouse.move(...p, { steps: 5 });
    await page.mouse.up();
    const label = await page.locator("main .bar .primary").innerText();
    const n = Number(label.match(/\d+/)![0]);
    expect(n).toBeGreaterThan(3);
    await page.keyboard.press("Enter");
    await page.waitForSelector("main.check .picture");
    expect(await page.locator(".steps .part", { hasText: "Selected trials" }).locator(".count").innerText()).toBe(String(n));
    const first = await trialNow(page);
    await page.keyboard.press("Enter");
    expect(await trialNow(page)).not.toBe(first);
  }, 30_000);

  test("a session from another address is opened only after a question that names the server", async () => {
    const zip = makeZip([{ path: "s/expt.mat", bytes: new Uint8Array(50) }]);
    let asked = 0;
    const other = Bun.serve({ port: 0, fetch: () => (asked++, new Response(zip, { headers: { "access-control-allow-origin": "*" } })) });
    try {
      const { page } = await open(browser, `${site.url}#session=${encodeURIComponent(`http://localhost:${other.port}/s.zip`)}`);
      const button = page.getByRole("button", { name: `Download from localhost:${other.port}` });
      await button.waitFor();
      expect(asked).toBe(0);
      await button.click();
      await page.waitForSelector(".steps");
      expect(asked).toBe(1);
      const plain = await open(browser, `${site.url}#session=http://example.org/s.zip`);
      expect(await plain.page.locator("[role=alert]").innerText()).toContain("https");
    } finally {
      void other.stop(true);
    }
  }, 30_000);

  test("a folder with several sessions: a list with progress, results beside the files, and the same again after a restart", async () => {
    const { page, problems } = await open(browser, site.url);
    await page.evaluate(async () => {
      // The origin private file system has the same interface as a folder on disk; only the picker is replaced.
      const study = await (await navigator.storage.getDirectory()).getDirectoryHandle("study", { create: true });
      for (const [name, size] of [["sp1", 100], ["sp2", 120]] as const) {
        const d = await study.getDirectoryHandle(name, { create: true });
        const out = await (await d.getFileHandle("data.mat", { create: true })).createWritable();
        await out.write(new Uint8Array(size));
        await out.close();
      }
      Object.assign(globalThis, { showDirectoryPicker: async () => study });
    });
    const list = () => page.locator(".empty li").allInnerTexts().then((l) => l.map((t) => t.replace(/\s+/g, " ").trim()));
    await page.getByRole("button", { name: "Open folder" }).click();
    await page.waitForSelector(".empty li");
    expect(await list()).toEqual(["sp1 Not begun", "sp2 Not begun"]);
    await page.getByRole("button", { name: "sp1" }).click();
    await page.waitForFunction(() => document.querySelector(".steps") && !document.querySelector(".analysing"));
    await acceptOrders(page);
    await page.keyboard.press("b");
    await page.waitForTimeout(150);
    const n = await left(page);
    for (const folder of [1, 2]) {
      await page.keyboard.press("Control+s");
      await page.waitForSelector(".save .primary:not(:disabled)");
      await page.keyboard.press("Enter");
      await page.waitForFunction((k) => document.querySelector(".save [role=status]")?.textContent?.match(k === 1 ? /Saved 2 files in study\/sp1\/parla-[-\d]{10}\.$/ : /parla-[-\d]{10}-2\.$/), folder);
      await page.waitForTimeout(100);
      if (folder === 1) await step(page, "Overview");
    }
    const written = await page.evaluate(async () => {
      const study = await (await navigator.storage.getDirectory()).getDirectoryHandle("study");
      const own = await study.getDirectoryHandle("sp1");
      const names: string[] = [];
      for await (const name of (own as unknown as { keys(): AsyncIterable<string> }).keys()) names.push(name);
      const results = await own.getDirectoryHandle(names.filter((n) => n.startsWith("parla")).sort()[0]!);
      return { names, log: await (await (await results.getFileHandle("decisions.json")).getFile()).text(), data: (await (await own.getFileHandle("data.mat")).getFile()).size };
    });
    expect(written.names).toHaveLength(3);
    expect(written.data).toBe(100);
    expect(written.log).toContain("marked as bad");
    // The page finds the folder again by itself where the browser allows it.
    await page.reload();
    await page.waitForFunction((n) => document.querySelector(".steps")?.textContent?.includes(`${n} left`), n);
    await page.locator(".top .file-name").click();
    await page.getByRole("menuitem", { name: "Other sessions in this folder" }).click();
    await page.waitForSelector(".empty li");
    expect(await list()).toEqual([`sp1 ${n} of 270 left`, "sp2 Not begun"]);
    expect(problems).toEqual([]);
  }, 30_000);

  test("keys on ?, and nothing is wider than a small screen with large text", async () => {
    const { page } = await openMock(browser, site.url);
    await page.keyboard.press("?");
    expect(await page.locator("dialog").isVisible()).toBe(true);
    await page.keyboard.press("Escape");
    expect(await page.locator("dialog").isVisible()).toBe(false);
    const small = await openMock(browser, site.url, { viewport: { width: 320, height: 690 }, text: 200, hasTouch: true });
    // Other computers have wider fonts.
    for (const font of ["", "DejaVu Sans, Verdana"]) for (const s of ["listen", "order/EH", "check", "overview", "save"]) {
      await small.page.evaluate((f) => { document.body.style.fontFamily = f; }, font);
      await small.page.getByLabel("Step", { exact: true }).selectOption(s);
      await small.page.waitForTimeout(200);
      const wide = await small.page.evaluate(() => [...document.querySelectorAll(".trials *")].filter((e) => e.getBoundingClientRect().right > 321 && !e.closest("svg, .overlay, .hidden, .status")).map((e) => `${e.tagName}.${e.className}`));
      expect(wide).toEqual([]);
    }
  }, 30_000);
});
