// The start page: what it tells people to do works.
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

const text = async (page: Page) => (await page.locator("body").innerText()).replace(/\s+/g, " ");
const pictures = async (page: Page) => {
  await page.evaluate(() => document.querySelectorAll("img").forEach((i) => (i.loading = "eager")));
  await page.waitForFunction(() => [...document.images].every((i) => i.complete));
};
const from = async (link: string) => {
  const s = await open(browser, site.url);
  // Scrolling to the link starts the pictures there; leaving then would cancel them, which counts as a failed request.
  await pictures(s.page);
  await s.page.getByRole("heading", { name: link }).getByRole("link").click();
  return s;
};

test("every link of the site leads somewhere, and every picture is there", async () => {
  const { page, problems } = await open(browser, site.url);
  const links = await page.locator("a").evaluateAll((all) => all.map((a) => (a as HTMLAnchorElement).href));
  for (const link of new Set(links.filter((l) => l.startsWith(site.url)).map((l) => l.replace(/#.*/, "")))) expect([link, (await fetch(link)).status]).toEqual([link, 200]);
  await pictures(page);
  expect(await page.evaluate(() => [...document.images].filter((i) => !i.naturalWidth).length)).toBe(0);
  expect(problems).toEqual([]);
}, 30_000);

test("nothing is wider than a small screen with large text, whatever the font", async () => {
  const { page } = await open(browser, site.url, { viewport: { width: 320, height: 690 }, text: 200 });
  for (const font of ["", "DejaVu Sans, Verdana"]) {
    await page.evaluate((f) => { document.body.style.fontFamily = f; }, font);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  }
}, 30_000);

test("a link to a sample from before there was a start page", async () => {
  const { page } = await open(browser, `${site.url}#sample=man`);
  await page.waitForURL(`${site.app}#sample=man`);
}, 30_000);

test("analyze: a phone, and the wrong speaker", async () => {
  const { page } = await from("Analyze a sentence");
  await settled(page);
  const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
  await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
  await settled(page);
  const before = (await text(page)).match(/F1 \d+/)?.[0];
  expect(before).toBeDefined();
  await page.getByLabel("Speaker").selectOption("male");
  await settled(page);
  expect((await text(page)).match(/F1 \d+/)?.[0]).not.toBe(before!);
}, 40_000);

test("prediction: a vowel, its source, another ceiling", async () => {
  const { page, problems } = await from("Look closer at a vowel");
  await settled(page);
  const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
  await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
  await page.locator(".tract").waitFor();
  await page.getByRole("button", { name: "Play voice source" }).click();
  await page.waitForSelector(".playhead:not([hidden])");
  await page.waitForFunction(() => !document.querySelector(".playhead"));
  await page.getByRole("button", { name: "Ceiling for this selection" }).click();
  await page.locator("tr", { hasText: "lowest" }).getByRole("radio").check();
  await page.getByText("Ceiling chosen by hand in 1 stretch").waitFor();
  expect(problems).toEqual([]);
}, 40_000);

test("vowels: hear one, open its sentence, a synthetic one, a glide", async () => {
  const { page, problems } = await from("See and hear vowels");
  await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
  const box = (await page.locator(".vowel-plane").boundingBox())!;
  const move = (x: number, y: number) => page.mouse.move(box.x + box.width * x, box.y + box.height * y);
  await move(0.63, 0.72);
  await page.mouse.down();
  await page.getByRole("button", { name: "Stop" }).waitFor();
  for (let i = 1; i <= 8; i++) await move(0.63 - 0.05 * i, 0.72 - 0.06 * i).then(() => page.waitForTimeout(30));
  await page.mouse.up();
  await page.getByRole("button", { name: "Play glide" }).waitFor();
  // A vowel in the plane: found through the table, which says where it is.
  await page.getByRole("button", { name: "iy", exact: true }).click();
  await page.locator(".token button").first().dblclick();
  await settled(page);
  expect(await page.locator(".measurements h2").innerText()).toBe("Selection");
  expect(problems).toEqual([]);
}, 40_000);

test("edit: shift, simplify, a longer word", async () => {
  const { page, problems } = await from("Change pitch and timing");
  await page.getByRole("button", { name: "Shift pitch" }).click();
  await page.getByRole("button", { name: "Simplify" }).click();
  await page.mouse.move(400, 170);
  await page.mouse.down();
  await page.mouse.move(520, 170, { steps: 5 });
  await page.mouse.up();
  await page.getByRole("button", { name: "Set duration", exact: true }).click();
  await page.getByRole("button", { name: "Play result" }).click();
  await page.waitForTimeout(800);
  expect(await page.getByRole("button", { name: "Reset duration" }).isEnabled()).toBe(true);
  expect(problems).toEqual([]);
}, 40_000);

test("formants: another vowel, original and result", async () => {
  const { page, problems } = await from("Change a vowel");
  await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
  const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
  await page.mouse.click(phones.x + phones.width * 0.83, phones.y + phones.height / 2);
  for (const [name, hz] of [["New F1, Hz", "330"], ["New F2, Hz", "2850"]] as const) {
    await page.getByLabel(name).fill(hz);
    await page.getByLabel(name).press("Enter");
    await page.waitForTimeout(300);
    expect(await page.getByLabel(name).inputValue()).toBe(hz);
  }
  expect((await text(page)).match(/F1 (\d+) F2/)?.[1]).toBe("551");
  const words = (await page.locator(".tier-body").nth(0).boundingBox())!;
  await page.mouse.click(words.x + words.width * 0.83, words.y + words.height / 2);
  for (const name of ["Play original", "Play result"]) {
    await page.getByRole("button", { name }).click();
    await page.waitForSelector(".playhead:not([hidden])");
    await page.waitForFunction(() => !document.querySelector(".playhead"));
  }
  expect(problems).toEqual([]);
}, 40_000);

test("batch: vowels, then whole files", async () => {
  const { page } = await from("Measure many files");
  const rows = page.locator("tbody tr");
  await page.waitForFunction(() => document.querySelectorAll("tbody tr").length > 50);
  await page.getByLabel("Part").selectOption({ label: "Whole files" });
  await page.waitForFunction(() => document.querySelectorAll("tbody tr").length === 8);
  expect(await rows.count()).toBe(8);
}, 40_000);

test("trials: order, a fix, conditions", async () => {
  const { page } = await from("Check a whole experiment");
  await page.waitForFunction(() => /\d+ left/.test(document.body.innerText) && !/Analysed \d+ of/.test(document.body.innerText), undefined, { timeout: 60_000 });
  await page.getByText("LPC order", { exact: true }).first().click();
  await page.waitForTimeout(500);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => /LPC order\s+1\/3/.test(document.body.innerText));
  await page.getByText("Check", { exact: true }).first().click();
  const left = async () => Number((await text(page)).match(/Check (\d+) left/)?.[1] ?? `none in: ${await text(page)}`);
  await page.waitForTimeout(1500);
  const before = await left();
  await page.keyboard.press("1");
  await page.waitForTimeout(500);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(500);
  expect(await left()).toBeLessThan(before);
  await page.getByText("Overview", { exact: true }).first().click();
  await page.getByRole("button", { name: "Show conditions" }).first().click();
  await page.getByRole("button", { name: "Show conditions" }).last().click();
  await page.waitForTimeout(500);
  expect(await text(page)).toContain("washout");
}, 90_000);
