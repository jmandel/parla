// Editing the sound: steps, what follows them, and the way back.
import { afterAll, beforeAll, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import { launch, open, openFiles, serve, settled } from "./harness";

const site = serve();
let browser: Browser;
beforeAll(async () => {
  browser = await launch();
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site.stop();
});

const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).click();
const group = (page: Page, name: string) => page.locator(".measurements summary", { hasText: name }).click();
const sound = async (page: Page) => {
  await press(page, "Edit");
  await page.getByLabel("Edit", { exact: true }).selectOption("sound");
  await page.getByRole("button", { name: "Cut", exact: true }).waitFor();
};
const sample = async (options = {}) => {
  const s = await open(browser, `${site.app}#sample=woman`, options);
  await settled(s.page);
  await sound(s.page);
  return s;
};
const deselect = async (page: Page) => {
  await page.locator("#tracks").focus();
  await page.keyboard.press("Escape");
};
const range = async (page: Page, from: number, to: number) => {
  await deselect(page);
  for (const label of from === to ? ["Start", "End"] : ["Start", "End", "Start"]) {
    const field = page.getByLabel(label, { exact: true });
    await field.fill(String(label === "End" ? to : from));
    await field.press("Enter");
  }
  await page.locator("#tracks").focus();
};
const duration = async (page: Page) => {
  await deselect(page);
  return Number(await page.getByLabel("Duration", { exact: true }).inputValue());
};
const steps = (page: Page) => page.locator(".steps li").allInnerTexts();
const stepped = (page: Page, n: number) => page.waitForFunction((n) => document.querySelectorAll(".steps li").length === n, n);
const labels = async (page: Page, tier: number) => {
  const waiting = page.waitForEvent("download");
  await press(page, "Analyze");
  await page.keyboard.press("Control+s");
  const text = await Bun.file((await (await waiting).path())!).text();
  await press(page, "Edit");
  return [...text.split(/item \[\d+\]:/)[tier + 1]!.matchAll(/xmin = (\S+)\s+xmax = (\S+)\s+text = "(.*)"/g)].map((m) => ({ from: Number(m[1]), to: Number(m[2]), text: m[3]! }));
};

test("cut with labels, undo, redo, and all of it after a reload", async () => {
  const { page, problems } = await sample();
  const before = await labels(page, 1);
  // "ao" of "shore".
  await range(page, 1.2245, 1.387);
  await page.keyboard.press("Control+x");
  await page.getByText("1 label removed: “ao”.").waitFor();
  // The notice has its own way back.
  await press(page, "Undo this step");
  await stepped(page, 0);
  expect(await page.locator(".message").count()).toBe(0);
  await press(page, "Redo");
  await stepped(page, 1);
  expect((await steps(page))[0]).toMatch(/^Cut 1\.2\d+–1\.38\d s$/);
  const cut = await duration(page);
  expect(cut).toBeGreaterThan(1.96);
  expect(cut).toBeLessThan(1.98);
  const after = await labels(page, 1);
  expect(after.map((v) => v.text)).toEqual(before.map((v) => v.text).filter((t) => t !== "ao"));
  // What comes later moved, and is as long as it was.
  const [k, earlier] = [after.find((v) => v.text === "k")!, before.find((v) => v.text === "k")!];
  expect(k.to - k.from).toBeCloseTo(earlier.to - earlier.from, 6);
  expect(earlier.from - k.from).toBeCloseTo(2.1351 - cut, 3);
  await press(page, "Undo");
  await stepped(page, 0);
  expect(await duration(page)).toBe(2.1351);
  expect(await labels(page, 1)).toEqual(before);
  await press(page, "Redo");
  await stepped(page, 1);
  expect(await labels(page, 1)).toEqual(after);
  await page.waitForTimeout(700);
  await page.goto(site.app);
  await settled(page);
  await sound(page);
  expect(await duration(page)).toBe(cut);
  await press(page, "Undo");
  await stepped(page, 0);
  expect(await labels(page, 1)).toEqual(before);
  expect(problems).toEqual([]);
}, 60_000);

test("no splinter of a label stays, wherever the zero crossings are", async () => {
  const { page } = await sample();
  const all = (await labels(page, 1)).filter((v) => v.text);
  // Every second phone, from the end, so that the times of the others stay.
  let n = 0;
  for (const v of all.filter((_, i) => i % 2).reverse()) {
    await range(page, v.from, v.to);
    await press(page, "Delete");
    await stepped(page, ++n);
  }
  expect((await labels(page, 1)).map((v) => v.text).filter(Boolean)).toEqual(all.filter((_, i) => i % 2 === 0).map((v) => v.text));
  expect((await labels(page, 1)).every((v) => v.to - v.from > 0.005)).toBe(true);
}, 60_000);

test("copy, paste with labels, at the cursor and over a selection", async () => {
  const { page } = await sample();
  await range(page, 1.6495, 2.0995);
  await page.keyboard.press("Control+c");
  await page.waitForFunction(() => !([...document.querySelectorAll("button")].find((b) => b.textContent!.startsWith("Paste")) as HTMLButtonElement).disabled);
  await range(page, 0.1, 0.1);
  await page.keyboard.press("Control+v");
  await stepped(page, 1);
  // What was pasted is selected.
  expect(Number(await page.getByLabel("Duration", { exact: true }).inputValue())).toBeCloseTo(0.45, 2);
  expect((await labels(page, 0)).filter((v) => v.text === "lake").length).toBe(2);
  expect(await duration(page)).toBeCloseTo(2.1351 + 0.45, 2);
  await range(page, 0, 0.5);
  await press(page, "Paste");
  await stepped(page, 2);
  expect((await steps(page))[1]).toMatch(/^Paste over 0–0\.\d+ s$/);
}, 60_000);

test("a selection silenced, reversed, faded, louder; everything filtered; the opened file stays", async () => {
  const { page } = await sample();
  await range(page, 0.6, 0.9);
  let n = 0;
  for (const name of ["Silence", "Reverse", "Fade in", "Fade out", "Change level"]) {
    await press(page, name);
    await stepped(page, ++n);
    expect(await page.locator(".measurements h2").innerText()).toBe("Selection");
  }
  await deselect(page);
  await group(page, "Filter everything");
  await press(page, "Filter");
  await stepped(page, ++n);
  await page.getByLabel("Type", { exact: true }).selectOption("noise");
  await press(page, "Reduce noise");
  await stepped(page, ++n);
  await group(page, "The whole recording");
  for (const name of ["Scale peak", "Scale intensity", "Subtract mean", "Lengthen"]) {
    await press(page, name);
    await stepped(page, ++n);
  }
  expect(await duration(page)).toBeCloseTo(2.1351 * 1.5, 1);
  expect((await labels(page, 0)).at(-1)!.to).toBeCloseTo(2.1351 * 1.5, 1);
  for (let i = 0; i < n; i++) await press(page, "Undo");
  await stepped(page, 0);
  expect(await duration(page)).toBe(2.1351);
}, 60_000);

test("changed pitch and formants become steps before the next one", async () => {
  const { page } = await sample();
  await page.getByLabel("Edit", { exact: true }).selectOption("pitch");
  await press(page, "Shift pitch");
  await page.getByLabel("Edit", { exact: true }).selectOption("formants");
  await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
  await press(page, "Scale all");
  await page.waitForTimeout(400);
  await page.getByLabel("Edit", { exact: true }).selectOption("sound");
  await range(page, 1.2245, 1.387);
  await press(page, "Cut");
  await stepped(page, 3);
  expect((await steps(page)).slice(0, 2)).toEqual(["Move formants", "Change pitch"]);
  await page.getByText("is now part of the sound").waitFor();
  await press(page, "Undo");
  await stepped(page, 2);
  await press(page, "Undo");
  await press(page, "Undo");
  await stepped(page, 0);
  await page.getByLabel("Edit", { exact: true }).selectOption("pitch");
  expect(await page.getByRole("button", { name: "Reset pitch" }).isEnabled()).toBe(true);
  // On purpose, and the analysis shows the result.
  await press(page, "Apply to the sound");
  await page.waitForFunction(() => ![...document.querySelectorAll("button")].some((b) => b.textContent === "Apply to the sound"));
  await press(page, "Analyze");
  await deselect(page);
  await settled(page);
  expect(Number(await page.locator("tr", { hasText: "Median" }).first().locator("td").first().innerText())).toBeGreaterThan(185);
}, 60_000);

test("another file: appended, converted, and still there after a reload", async () => {
  const { page } = await sample();
  await group(page, "Other files and channels");
  const waiting = page.waitForEvent("filechooser");
  await press(page, "Append a file");
  await (await waiting).setFiles(`${import.meta.dir}/../../parity/audio/stereo_offset.wav`);
  await stepped(page, 1);
  await page.getByText(/“stereo_offset\.wav” has been (resampled|converted)/).waitFor();
  expect(await steps(page)).toEqual(["Append “stereo_offset.wav”"]);
  const long = await duration(page);
  expect(long).toBeGreaterThan(2.3);
  await page.waitForTimeout(700);
  await page.goto(site.app);
  await settled(page);
  await sound(page);
  expect(await duration(page)).toBe(long);
  // Not a sound: said so, and nothing is done.
  await group(page, "Other files and channels");
  const again = page.waitForEvent("filechooser");
  await press(page, "Put a file before");
  await (await again).setFiles(`${import.meta.dir}/sound.test.ts`);
  await page.locator(".message").waitFor();
  expect((await steps(page)).length).toBe(1);
}, 60_000);

test("channels: another one analysed or heard, one kept, and back", async () => {
  const { page, problems } = await open(browser, site.app);
  await openFiles(page, "stereo_offset.wav");
  await settled(page);
  const intensity = async () => {
    await settled(page);
    return Number(await page.locator("section", { has: page.getByRole("heading", { name: "Intensity" }) }).locator("td").first().innerText());
  };
  const mean = await intensity();
  await page.getByLabel("Analyse").selectOption({ label: "Channel 1" });
  await page.waitForTimeout(500);
  const first = await intensity();
  await page.getByLabel("Analyse").selectOption({ label: "Channel 2" });
  await page.waitForTimeout(500);
  const second = await intensity();
  expect(new Set([mean, first, second]).size).toBe(3);
  await page.getByLabel("Hear").selectOption({ label: "Channel 2" });
  await press(page, "Play");
  await page.waitForSelector(".playhead:not([hidden])");
  await press(page, "Undo");
  await page.waitForTimeout(500);
  expect(await intensity()).toBe(first);
  await sound(page);
  await group(page, "Other files and channels");
  await press(page, "Keep this channel");
  await stepped(page, 1);
  await press(page, "Analyze");
  // One channel has no choice of channels.
  expect(await page.getByLabel("Analyse").count()).toBe(0);
  expect(await intensity()).toBe(first);
  await press(page, "Undo");
  await page.getByLabel("Analyse").waitFor();
  expect(await intensity()).toBe(first);
  expect(problems).toEqual([]);
}, 40_000);

test("corrected pitch follows a cut", async () => {
  const { page } = await sample();
  await press(page, "Analyze");
  await press(page, "Correct pitch");
  await range(page, 1.66, 1.76);
  await press(page, "Octave down");
  await page.getByText(/^\d+ frames corrected\./).waitFor();
  const before = await page.getByText(/^\d+ frames corrected\./).innerText();
  await sound(page);
  await range(page, 0.6, 0.9);
  await press(page, "Cut");
  await stepped(page, 1);
  await press(page, "Analyze");
  await settled(page);
  expect(await page.getByText(/^\d+ frames corrected\./).innerText()).toBe(before);
  // A cut through the corrected stretch takes its frames along; what is left of it stays corrected.
  await sound(page);
  await range(page, 1.38, 1.42);
  await press(page, "Cut");
  await stepped(page, 2);
  await press(page, "Analyze");
  await settled(page);
  const left = Number((await page.getByText(/^\d+ frames corrected/).innerText()).match(/\d+/)![0]);
  expect(left).toBeGreaterThan(2);
  expect(left).toBeLessThan(Number(before.match(/\d+/)![0]));
}, 40_000);

test("text fields keep their own cut and paste, and a small screen with large text has room for all", async () => {
  const { page } = await sample({ viewport: { width: 320, height: 690 }, hasTouch: true, isMobile: true, text: 200 }).catch(async () => {
    // On a phone, the modes are in a list.
    const s = await open(browser, `${site.app}#sample=woman&edit`, { viewport: { width: 320, height: 690 }, hasTouch: true, isMobile: true, text: 200 });
    await s.page.getByLabel("Edit", { exact: true }).selectOption("sound");
    return s;
  });
  for (const name of ["Filter everything", "The whole recording", "Other files and channels"]) await group(page, name);
  const wide = await page.evaluate(() => [...document.querySelectorAll("button, input, select, h3, summary, li")].filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5).map((e) => e.textContent));
  expect(wide).toEqual([]);
  const field = page.getByLabel("Start", { exact: true });
  await field.fill("0.5");
  await field.press("Enter");
  await field.selectText();
  await page.keyboard.press("Control+x");
  expect(await steps(page)).toEqual([]);
}, 60_000);
