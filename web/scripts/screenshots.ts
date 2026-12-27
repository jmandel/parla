// Pictures of the running app for README and link previews: bun scripts/screenshots.ts, after bun run build.
// Needs Chromium (see e2e/harness.ts) and ImageMagick, which makes the pictures for README smaller.
import { rm } from "node:fs/promises";
import { join } from "node:path";
import { $ } from "bun";
import { launch, open, serve, settled } from "../e2e/harness";

const web = join(import.meta.dir, "..");
const site = serve();
const browser = await launch();

/** Opens the sample and selects the vowel of "shore". */
async function shot(path: string, width: number, height: number, scale: number, colorScheme: "light" | "dark") {
  const { page, problems } = await open(browser, `${site.url}#sample=woman`, { viewport: { width, height }, deviceScaleFactor: scale, colorScheme });
  await settled(page);
  const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
  await page.mouse.click(phones.x + phones.width * 0.61, phones.y + phones.height / 2);
  await page.mouse.move(2, 2);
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
await browser.close();
site.stop();
