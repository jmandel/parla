// Pictures of the running app for README, link previews and the start page: bun scripts/screenshots.ts, after bun run build.
// Needs Chromium (see e2e/harness.ts) and ImageMagick, which makes the pictures for README smaller.
import { rm } from "node:fs/promises";
import { join } from "node:path";
import { $ } from "bun";
import type { Page } from "playwright-core";
import { launch, open, serve, settled } from "../e2e/harness";

const web = join(import.meta.dir, "..");
const site = serve();
const browser = await launch();

/** Opens the sample and selects the vowel of "shore". */
async function shot(path: string, width: number, height: number, scale: number, colorScheme: "light" | "dark") {
  const { page, problems } = await open(browser, `${site.app}#sample=woman`, { viewport: { width, height }, deviceScaleFactor: scale, colorScheme });
  await settled(page);
  const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
  await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
  await page.mouse.move(page.viewportSize()!.width - 2, page.viewportSize()!.height - 2);
  await settled(page);
  await page.screenshot({ path });
  if (problems.length) throw new Error(problems.join("\n"));
  await page.context().close();
}

for (const scheme of ["light", "dark"] as const) {
  const name = join(web, `../docs/screenshot-${scheme}`);
  await shot(`${name}.png`, 1360, 850, 2, scheme);
  await $`magick ${name}.png -quality 85 ${name}.webp`;
  await rm(`${name}.png`);
}
await shot(join(web, "public/preview.png"), 1000, 525, 1.2, "light");

// The start page: one picture of each demo, in the state that its instructions lead to.
const home = join(web, "home");
await $`mkdir -p ${home}`;
const speaking = await launch(["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", `--use-file-for-fake-audio-capture=${join(web, "samples/sentence_woman.wav")}%noloop`]);
const demos: Record<string, (page: Page) => Promise<unknown>> = {
  "analyze app.html#sample=woman": async (page) => {
    await settled(page);
    const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
    await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
    await settled(page);
  },
  "record app.html": async (page) => {
    await page.getByRole("button", { name: "Record", exact: true }).click();
    await page.waitForTimeout(2800);
    await page.getByRole("button", { name: "Stop" }).click();
    await page.getByRole("button", { name: "Find words" }).click();
    await page.locator("[data-tier='1']").waitFor();
    const words = (await page.locator(".tier-body").first().boundingBox())!;
    await page.mouse.click(words.x + words.width * 0.65, words.y + words.height / 2);
    await settled(page);
  },
  "pitch app.html#sample=man&pitch": async (page) => {
    await settled(page);
    const words = (await page.locator(".tier-body").first().boundingBox())!;
    await page.mouse.click(words.x + words.width * 0.35, words.y + words.height / 2);
    await page.getByRole("button", { name: "Octave down" }).click();
    await settled(page);
  },
  "sound app.html#sample=woman&sound": async (page) => {
    await page.locator(".tier-body").first().waitFor();
    await page.waitForTimeout(1500);
    const words = (await page.locator(".tier-body").first().boundingBox())!;
    await page.mouse.click(words.x + words.width * 0.4, words.y + words.height / 2);
    await page.getByRole("button", { name: "Cut", exact: true }).click();
    await page.waitForTimeout(1200);
  },
  "prediction app.html#sample=woman&prediction": async (page) => {
    await page.waitForSelector('.measurements:not([aria-busy="true"]) .values');
    const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
    await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
    await page.locator(".tract").waitFor();
    await page.getByRole("button", { name: "Play voice source" }).evaluate((e) => e.scrollIntoView({ block: "end" }));
    await page.waitForTimeout(700);
  },
  "vowels app.html#sample=batch&vowels": async (page) => {
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
    const box = (await page.locator(".vowel-plane").boundingBox())!;
    const at = (x: number, y: number): [number, number] => [box.x + box.width * x, box.y + box.height * y];
    // The diphthong of "I", as the instructions say.
    await page.mouse.move(...at(0.63, 0.72));
    await page.mouse.down();
    for (let i = 1; i <= 12; i++) await page.mouse.move(...at(0.63 - 0.03 * i, 0.72 - 0.3 * Math.sin((i / 12) * (Math.PI / 2)))).then(() => page.waitForTimeout(20));
    await page.mouse.up();
    await page.waitForTimeout(700);
  },
  "formants app.html#sample=woman&formants": async (page) => {
    await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
    const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
    await page.mouse.click(phones.x + phones.width * 0.83, phones.y + phones.height / 2);
    for (const [name, hz] of [["New F1, Hz", "330"], ["New F2, Hz", "2850"]] as const) {
      await page.getByLabel(name).fill(hz);
      await page.getByLabel(name).press("Enter");
      await page.waitForTimeout(400);
    }
    await page.getByRole("button", { name: "Play result" }).click();
    await page.waitForFunction(() => document.querySelector(".measured")?.textContent !== "" && !document.querySelector(".playhead"));
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.waitForTimeout(500);
  },
  "edit app.html#sample=man&edit": async (page) => {
    await page.getByRole("button", { name: "Shift pitch" }).click();
    await page.waitForTimeout(1000);
  },
  "batch app.html#sample=batch": (page) => page.waitForTimeout(5000),
  "trials trials.html#sample": async (page) => {
    await page.waitForFunction(() => /\d+ left/.test(document.body.innerText) && !/Analysed \d+ of/.test(document.body.innerText));
    await page.getByText("LPC order", { exact: true }).first().click();
    await page.waitForTimeout(1200);
  },
};
for (const scheme of ["light", "dark"] as const) {
  for (const [demo, prepare] of Object.entries(demos)) {
    const [name, path] = demo.split(" ") as [string, string];
    const { page } = await open(speaking, site.url + path, { viewport: { width: 1100, height: 688 }, deviceScaleFactor: 1, colorScheme: scheme, permissions: ["microphone"] });
    await prepare(page);
    await page.mouse.move(page.viewportSize()!.width - 2, page.viewportSize()!.height - 2);
    await page.screenshot({ path: `${home}/x.png` });
    await $`magick ${home}/x.png -resize 800x500! -quality 82 ${home}/${name}-${scheme}.webp`;
    await page.context().close();
  }
}
await rm(`${home}/x.png`);
await speaking.close();
await browser.close();
site.stop();
