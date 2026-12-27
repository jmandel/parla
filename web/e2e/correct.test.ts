// Correcting pitch and pulses by hand.
import { afterAll, beforeAll, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import { launch, open, serve, settled } from "./harness";

const site = serve();
let browser: Browser;
beforeAll(async () => {
  browser = await launch();
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site.stop();
});

const sample = async (options = {}) => {
  const s = await open(browser, `${site.app}#sample=man`, options);
  await settled(s.page);
  return s;
};
const range = async (page: Page, from: number, to: number) => {
  // A cursor has no start and end.
  await page.locator("#tracks").focus();
  await page.keyboard.press("Escape");
  for (const label of from === to ? ["Start", "End"] : ["Start", "End", "Start"]) {
    const field = page.getByLabel(label, { exact: true });
    await field.fill(String(label === "End" ? to : from));
    await field.press("Enter");
  }
  await settled(page);
};
const pitch = async (page: Page, row = "Median") => Number(await page.locator("section", { has: page.getByRole("heading", { name: "Pitch", exact: true }) }).locator("tr", { hasText: row }).locator("td").first().innerText());
const press = (page: Page, name: string) => page.getByRole("button", { name, exact: true }).click();
const track = async (page: Page) => {
  const waiting = page.waitForEvent("download");
  await press(page, "Export");
  await page.getByRole("menuitem", { name: "Pitch track" }).click();
  return (await Bun.file((await (await waiting).path())!).text()).replace("﻿", "").trim().split("\r\n").map((l) => l.split(","));
};

test("octaves, voiceless and as measured, for the selection; counted, undone, kept", async () => {
  const { page, problems } = await sample();
  await range(page, 0.45, 0.6);
  const measured = await pitch(page);
  await press(page, "Correct pitch");
  await press(page, "Octave down");
  await page.getByText(/^1\d frames corrected\./).waitFor();
  await settled(page);
  expect(measured / (await pitch(page))).toBeCloseTo(2, 1);
  const rows = await track(page);
  expect(rows[0]!.at(-1)).toBe("corrected");
  expect(rows.slice(1).every((r) => r.at(-1) === "1")).toBe(true);
  // Up again is as measured: nothing is corrected any more.
  await press(page, "Octave up");
  await page.waitForFunction(() => !document.querySelector(".measurements")!.textContent!.includes("corrected."));
  await settled(page);
  expect(await pitch(page)).toBe(measured);
  await press(page, "Octave up");
  await page.getByText(/frames? ha(s|ve) no candidate an octave higher/).waitFor();
  await press(page, "Unvoice");
  await page.getByText(/^1\d frames corrected\./).waitFor();
  await settled(page);
  expect(await page.locator("section", { hasText: "Pitch" }).first().innerText()).toContain("Median\t–");
  // After a reload the corrections are there, and so is Undo.
  await page.waitForTimeout(700);
  await page.goto(site.app);
  await settled(page);
  await page.getByText(/^1\d frames corrected\./).waitFor();
  await press(page, "Undo");
  await settled(page);
  expect(await pitch(page)).toBe(measured);
  await press(page, "Redo");
  await press(page, "Undo all");
  await settled(page);
  expect(await pitch(page)).toBe(measured);
  expect(problems).toEqual([]);
}, 60_000);

test("a click chooses a candidate; a drag from there still selects", async () => {
  const { page } = await sample();
  await range(page, 0.45, 0.6);
  await press(page, "Zoom to selection");
  await press(page, "Correct pitch");
  await page.waitForTimeout(500);
  const box = (await page.locator(".spectrogram-track").boundingBox())!;
  // The candidate an octave down lies at half the frequency; the axis goes up to 400 Hz for a contour up to 159 Hz.
  const [time, hz] = (await track(page)).slice(1).map((r) => r.map(Number))[6]!;
  const plot = await page.evaluate(() => [5.4, 4].map((x) => x * 0.75 * parseFloat(getComputedStyle(document.documentElement).fontSize))) as [number, number];
  const [from, to] = (await page.locator(".overview").getAttribute("aria-valuetext"))!.match(/[\d.]+/g)!.map(Number);
  const place = { x: plot[0] + ((box.width - plot[0] - plot[1]) * (time! - from!)) / (to! - from!), y: box.height * (1 - hz! / 2 / 400) };
  await page.mouse.click(box.x + place.x, box.y + place.y);
  await page.getByText("1 frame corrected.").waitFor();
  await page.mouse.move(box.x + place.x + 60, box.y + place.y);
  await page.mouse.down();
  await page.mouse.move(box.x + place.x + 160, box.y + place.y, { steps: 5 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(await page.getByText("1 frame corrected.").count()).toBe(1);
  expect(Number(await page.getByLabel("Duration", { exact: true }).inputValue())).toBeGreaterThan(0.01);
}, 40_000);

test("other settings lose no correction: what does not fit is counted and comes back", async () => {
  const { page } = await sample();
  await range(page, 0.45, 0.6);
  await press(page, "Correct pitch");
  await press(page, "Octave down");
  const count = page.getByText(/^1\d frames corrected\./);
  await count.waitFor();
  const before = await count.innerText();
  await page.getByRole("button", { name: "Settings" }).click();
  await page.locator(".settings summary", { hasText: "Pitch" }).click();
  const floor = page.locator(".settings details[open]").getByLabel("Pitch floor");
  const old = await floor.inputValue();
  // An octave down is about 65 Hz, below this floor.
  await floor.fill("100");
  await floor.press("Enter");
  await page.getByText(/corrections do not fit this analysis/).waitFor();
  await floor.fill(old);
  await floor.press("Enter");
  await page.waitForFunction((t) => [...document.querySelectorAll(".hint")].some((e) => e.textContent!.startsWith(t.replace(/ Undo all$/, ""))), before);
}, 40_000);

test("commands for the whole contour, and Edit starts from the corrected one", async () => {
  const { page } = await sample();
  await press(page, "Correct pitch");
  await press(page, "Interpolate");
  await page.getByText("contour changed by 1 command").waitFor();
  await settled(page);
  const rows = await track(page);
  expect(rows.some((r) => r.at(-1) === "2")).toBe(true);
  await press(page, "Undo all");
  await range(page, 0, 1.9);
  await press(page, "Octave down");
  await page.getByText(/frames corrected/).waitFor();
  await press(page, "Edit");
  await page.waitForTimeout(800);
  await press(page, "Play result");
  await page.waitForSelector(".playhead:not([hidden])");
  // The axis of the pitch track follows the points, an octave lower than the 130 Hz of this voice.
  const lowest = await page.evaluate(() => new Promise<number>((done) => {
    const r = indexedDB.open("parla", 1);
    r.onsuccess = () => {
      const all = r.result.transaction("work").objectStore("work").getAll();
      all.onsuccess = () => done(all.result[0].doc.pitchEdits.corrections.filter((c: { frequency: number }) => c.frequency > 0)[0].frequency);
    };
  }));
  expect(lowest).toBeLessThan(100);
}, 40_000);

test("pulses: added at the cursor, removed in a selection, and jitter follows", async () => {
  const { page } = await sample();
  await range(page, 0.45, 0.6);
  const jitter = () => page.locator("tr", { hasText: "Jitter (local)" }).locator("td").first().innerText();
  const before = await jitter();
  await press(page, "Correct pulses");
  await range(page, 0.5, 0.52);
  await press(page, "Remove pulses");
  await page.getByText(/^Pulses corrected by hand: \d removed\./).waitFor();
  await range(page, 0.45, 0.6);
  expect(await jitter()).not.toBe(before);
  await range(page, 0.51, 0.51);
  await press(page, "Add pulse");
  await page.getByText(/^Pulses corrected by hand: 1 added, \d removed\./).waitFor();
  await press(page, "Undo all");
  await range(page, 0.45, 0.6);
  expect(await jitter()).toBe(before);
}, 40_000);
