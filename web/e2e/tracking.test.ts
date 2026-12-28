// "How Praat tracks formants": reachable, its example works under the rules of the site for scripts, and it fits small screens.
import { afterAll, beforeAll, expect, test } from "bun:test";
import type { Browser } from "playwright-core";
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

test("from the start page, through the example, to the end and back", async () => {
  const { page, problems } = await open(browser, site.url);
  // Leaving while pictures still load would count as failed requests.
  await page.evaluate(() => document.querySelectorAll("img").forEach((i) => (i.loading = "eager")));
  await page.waitForFunction(() => [...document.images].every((i) => i.complete));
  await page.getByRole("link", { name: "How Praat tracks formants" }).click();
  await page.getByRole("heading", { name: "How Praat tracks formants" }).waitFor();
  const next = page.getByRole("button", { name: "Next" });
  const totals = () => page.locator("#tr text.b").allTextContents();
  expect(await totals()).toEqual(["1", "4"]);
  for (let i = 0; i < 5; i++) await next.click();
  expect(await next.isDisabled()).toBe(true);
  expect(await totals()).toEqual(["1", "4", "5", "4", "6", "6", "7", "9", "8", "12"]);
  expect(await page.locator("#tr .node.path").count()).toBe(5);
  await page.getByRole("button", { name: "Back" }).click();
  expect(await next.isEnabled()).toBe(true);
  const links = await page.locator("a").evaluateAll((all) => all.map((a) => (a as HTMLAnchorElement).href));
  for (const link of links.filter((l) => l.startsWith(site.url))) expect([link, (await fetch(link.replace(/#.*/, ""))).status]).toEqual([link, 200]);
  expect(problems).toEqual([]);
}, 30_000);

test("nothing is wider than a small screen with large text", async () => {
  for (const name of ["formant-tracking", "praat-and-audapter"]) {
    const { page, problems } = await open(browser, `${site.url}${name}.html`, { viewport: { width: 320, height: 690 }, text: 200 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
    expect(await page.evaluate(() => getComputedStyle(document.querySelector("figure svg")!).display)).toBe("block");
    const links = await page.locator("a").evaluateAll((all) => all.map((a) => (a as HTMLAnchorElement).href));
    for (const link of links.filter((l) => l.startsWith(site.url))) expect([link, (await fetch(link.replace(/#.*/, ""))).status]).toEqual([link, 200]);
    expect(problems).toEqual([]);
  }
}, 30_000);

test("Audapter's method: from the page, switched on, changed and off again", async () => {
  const { page, problems } = await open(browser, `${site.url}praat-and-audapter.html`);
  await page.getByRole("link", { name: "Try it in Parla." }).click();
  const difference = page.getByText(/F1 is more than 20 % away from Praat’s in \d+ %/);
  await difference.waitFor();
  await settled(page);
  const f2 = () => page.locator(".values.columns tbody tr").nth(1).innerText();
  const audapter = await f2();
  const standard = await difference.innerText();
  await page.getByLabel("LPC order").selectOption("9");
  await page.waitForFunction((before) => ![...document.querySelectorAll(".hint")].some((e) => (e as HTMLElement).innerText === before) && /F1 is more/.test(document.body.innerText), standard);
  for (const past of ["viterbi", "nothing"]) {
    await page.getByLabel("Earlier snapshots").selectOption(past);
    await difference.waitFor();
  }
  // The experiment does not come back with the recording, by its own address or from the list.
  await page.waitForTimeout(1500);
  const again = await page.context().newPage();
  await again.goto(`${site.app}#sample=woman`);
  await settled(again);
  expect(await again.getByLabel("LPC order").count()).toBe(0);
  await again.close();
  await page.getByRole("button", { name: "Back to Praat’s method" }).click();
  await settled(page);
  expect(await page.getByLabel("LPC order").count()).toBe(0);
  const praat = await f2();
  expect(praat).not.toBe(audapter);
  // The same as if it had never been on.
  const other = await open(browser, `${site.app}#sample=woman`);
  await settled(other.page);
  expect(await other.page.locator(".values.columns tbody tr").nth(1).innerText()).toBe(praat);
  expect([...problems, ...other.problems]).toEqual([]);
}, 40_000);
