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
const from = async (link: string) => {
  const s = await open(browser, site.url);
  await s.page.getByRole("heading", { name: link }).getByRole("link").click();
  return s;
};

test("every link of the site leads somewhere, and every picture is there", async () => {
  const { page, problems } = await open(browser, site.url);
  const links = await page.locator("a").evaluateAll((all) => all.map((a) => (a as HTMLAnchorElement).href));
  for (const link of new Set(links.filter((l) => l.startsWith(site.url)).map((l) => l.replace(/#.*/, "")))) expect([link, (await fetch(link)).status]).toEqual([link, 200]);
  await page.evaluate(() => document.querySelectorAll("img").forEach((i) => (i.loading = "eager")));
  await page.waitForFunction(() => [...document.images].every((i) => i.complete));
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
  await page.getByLabel("Speaker").selectOption({ label: "Adult male" });
  await settled(page);
  expect((await text(page)).match(/F1 \d+/)?.[0]).not.toBe(before!);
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
