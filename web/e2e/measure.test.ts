// More measurements: pictures in the place of the spectrogram, bands and slopes of spectra, the excitation ratio, Batch.
import { afterAll, beforeAll, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import { launch, open, openSettings, serve, settled } from "./harness";

const site = serve();
let browser: Browser;
beforeAll(async () => {
  browser = await launch();
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site.stop();
});
const sample = async (link = "woman") => {
  const s = await open(browser, `${site.app}#sample=${link}`);
  if (link === "woman") await settled(s.page);
  return s;
};
const cell = (page: Page, row: string) => page.locator("tr", { hasText: row }).first().locator("td").first();
/** The numbers of the picture itself, without the axes. */
const picture = (page: Page) =>
  page.locator(".spectrogram-track canvas").first().evaluate((c: HTMLCanvasElement) => {
    const { data } = c.getContext("2d")!.getImageData(c.width * 0.3, c.height * 0.2, c.width * 0.4, c.height * 0.6);
    let sum = 0;
    for (let i = 0; i < data.length; i += 4) sum += data[i]!;
    return Math.round((40 * sum) / data.length);
  });

test("each picture is drawn, named under the pointer, saved with the document and taken back", async () => {
  const { page, problems } = await sample();
  const before = await picture(page);
  await openSettings(page);
  await page.locator(".settings summary", { hasText: "Spectrogram" }).click();
  const seen = new Set([before]);
  const box = (await page.locator(".spectrogram-track").boundingBox())!;
  for (const [kind, words] of [["bark", / bark, \d+ Hz$/], ["mel", / mel, \d+ Hz$/], ["cochleagram", / bark, \d+ Hz$/], ["mfcc", /^coefficient \d+$/]] as const) {
    await page.getByLabel("Show", { exact: true }).selectOption(kind);
    await page.waitForTimeout(700);
    seen.add(await picture(page));
    await page.mouse.move(box.x + 300, box.y + 100 + seen.size);
    expect(await page.locator(".readout").innerText()).toMatch(words);
  }
  expect(seen.size).toBe(5);
  await page.waitForTimeout(500);
  await page.reload();
  await settled(page);
  await page.locator(".settings summary", { hasText: "Spectrogram" }).click();
  expect(await page.getByLabel("Show", { exact: true }).inputValue()).toBe("mfcc");
  await page.getByRole("button", { name: "Standard settings" }).click();
  await page.waitForTimeout(700);
  expect(await picture(page)).toBe(before);
  expect(problems).toEqual([]);
}, 60_000);

test("bands of the spectrum, the nearest peak, slopes of the average", async () => {
  const { page, problems } = await sample();
  for (const [label, v] of [["End", "1.387"], ["Start", "1.2245"]] as const) {
    await page.getByLabel(label, { exact: true }).fill(v);
    await page.getByLabel(label, { exact: true }).press("Enter");
  }
  await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
  await page.getByText("Click the spectrum for the nearest peak.").waitFor();
  await page.locator(".spectrum").scrollIntoViewIfNeeded();
  const box = (await page.locator(".spectrum").boundingBox())!;
  // 1 kHz of 8.
  await page.mouse.click(box.x + box.width / 8, box.y + 30);
  const peak = page.getByText(/^Peak at [\d.]+ Hz, [\d.]+ dB\/Hz$/);
  await peak.waitFor();
  expect(Math.abs(Number((await peak.innerText()).match(/[\d.]+/)![0]) - 1000)).toBeLessThan(100);
  await page.getByRole("button", { name: "More values of the spectrum" }).click();
  const energy = cell(page, "High − low, energy");
  await page.waitForFunction(() => /High − low, energy\s*[\d.−]+/.test(document.body.innerText));
  const before = await energy.innerText();
  await page.getByLabel("High band, from, Hz").fill("2000");
  await page.getByLabel("High band, from, Hz").press("Enter");
  await page.waitForFunction((v) => [...document.querySelectorAll("tr")].find((r) => r.textContent!.includes("High − low, energy"))!.querySelector("td")!.textContent !== v, before);
  await page.getByLabel("Type", { exact: true }).selectOption("average");
  await page.waitForFunction(() => /Slope: high − low\s*[\d.−]+/.test(document.body.innerText));
  const all = await cell(page, "Slope: high − low").innerText();
  await page.getByLabel("Average of").selectOption("voice");
  await page.waitForFunction((v) => [...document.querySelectorAll("tr")].find((r) => r.textContent!.includes("Slope: high − low"))!.querySelector("td")!.textContent !== v, all);
  await page.getByLabel("Average of").selectOption("harmonics");
  await page.getByText("choose Everything or Voice only").waitFor();
  expect(problems).toEqual([]);
}, 60_000);

test("Batch: the further values are measured when their column is chosen", async () => {
  const { page } = await sample("batch");
  await page.waitForFunction(() => document.querySelectorAll("tbody tr").length > 50 && !document.body.innerText.includes("Waiting"));
  await page.getByLabel("Spectrum bands, GNE").check();
  await page.waitForFunction(() => /GNE/.test(document.querySelector("thead")!.textContent!) && !document.body.innerText.includes("Waiting"), undefined, { timeout: 60_000 });
  const last = (await page.locator("tbody tr").first().locator("td").last().innerText()).trim();
  expect(last).toMatch(/^(0\.\d{3}|–)$/);
  // Another band measures again.
  const slope = () => page.locator("tbody tr").first().locator("td").nth(-5).innerText();
  await page.locator("summary", { hasText: "Bands" }).click();
  const [before] = [await slope()];
  await page.getByLabel("LTAS high band, from, Hz").fill("3000");
  await page.getByLabel("LTAS high band, from, Hz").press("Enter");
  await page.waitForFunction((v) => {
    const cells = document.querySelectorAll("tbody tr:first-child td");
    return cells.length > 9 && cells[cells.length - 5]!.textContent !== v && !document.body.innerText.includes("Waiting");
  }, before, { timeout: 60_000 });
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export CSV" }).click();
  const [head, ...rows] = (await Bun.file((await (await waiting).path())!).text()).trim().split("\r\n").map((l) => l.split(","));
  const at = head!.indexOf("ltas_slope_db");
  expect(at).toBeGreaterThan(0);
  expect(rows.every((r) => r[at] !== "")).toBe(true);
}, 90_000);
