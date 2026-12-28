// From the microphone to words and phones that can be corrected.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { launch, open, openFiles, serve, settled } from "./harness";

const SAMPLE = join(import.meta.dir, "../samples/sentence_woman.wav");
const site = serve();
let browser: Browser;
beforeAll(async () => {
  browser = await launch(["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", `--use-file-for-fake-audio-capture=${SAMPLE}%noloop`]);
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site.stop();
});

const line = (page: Page) => page.getByRole("textbox", { name: "Words" });
const write = async (page: Page, text: string) => {
  await line(page).fill(text);
  await line(page).press("Enter");
  await page.locator(".word-line").getByRole("button", { name: "Update" }).waitFor();
};
const ready = (page: Page) => page.waitForFunction(() => !document.querySelector(".word-line [role=status]")?.textContent && !!document.querySelector(".word-line textarea"));
/** Something in the menu beside the line. */
const choose = async (page: Page, name: string | RegExp) => {
  await page.locator(".word-line").getByRole("button", { name: "More about words" }).click();
  await page.getByRole("menuitemcheckbox", { name }).click();
  await page.waitForTimeout(100);
  await ready(page);
};
type Tier = { name: string; intervals: [from: number, to: number, text: string][] };
async function tiers(page: Page): Promise<Tier[]> {
  const waiting = page.waitForEvent("download");
  await page.keyboard.press("Control+s");
  const text = await Bun.file((await (await waiting).path())!).text();
  return text.split(/item \[\d+\]:/).slice(1).map((t) => ({
    name: t.match(/name = "(.*)"/)![1]!,
    intervals: [...t.matchAll(/xmin = (\S+)\s+xmax = (\S+)\s+text = "(.*)"/g)].map((m) => [Number(m[1]), Number(m[2]), m[3]!]),
  }));
}
const said = (t: Tier) => t.intervals.map((v) => v[2]).filter(Boolean).join(" ");
async function sample(): Promise<{ page: Page; problems: string[] }> {
  const s = await open(browser, `${site.app}#sample=man`);
  await settled(s.page);
  await s.page.getByRole("button", { name: "Label words" }).click();
  return s;
}
const SENTENCE = "They were following the shore of a lake.";
const record = async (page: Page) => {
  await page.getByRole("button", { name: "Record", exact: true }).click();
  await page.waitForTimeout(3000);
  await page.getByRole("button", { name: "Stop" }).click();
};
/** The words of another recording than the one named `before`. */
const heard = async (page: Page, before = "") => {
  await page.waitForFunction((old) => {
    const name = document.querySelector<HTMLElement>(".file-name")?.innerText;
    return !!name && name !== old && !!document.querySelector("[data-tier='1']") && !!document.querySelector<HTMLTextAreaElement>(".word-line textarea")?.value;
  }, before, { timeout: 40_000 });
  return line(page).inputValue();
};

test("record, and the words are found, labelled and shown", async () => {
  const { page, problems } = await open(browser, site.app, { permissions: ["microphone"], findWords: true });
  await record(page);
  // Nobody touches anything after Stop, also not the first time.
  expect(await heard(page)).toBe(SENTENCE);
  const [words, phones] = (await tiers(page)) as [Tier, Tier];
  expect(said(words)).toBe(SENTENCE);
  expect(phones.intervals.length).toBeGreaterThan(15);
  // The picture shows the speech, not the silence after it, which stays in the recording.
  const seen = page.getByRole("scrollbar", { name: "Visible part" });
  expect(Number(await seen.getAttribute("aria-valuenow"))).toBeGreaterThan(0);
  expect(words.intervals.at(-1)![1]).toBeGreaterThan(2.5);

  // A click on a word of the line selects it in the recording.
  const box = (await line(page).boundingBox())!;
  await page.mouse.click(box.x + 20, box.y + box.height / 2);
  const they = words.intervals.find((v) => v[2] === "They")!;
  expect(Number(await page.getByLabel("Start", { exact: true }).inputValue())).toBeCloseTo(they[0], 3);

  // From now on nobody has to ask for it.
  const before = await page.locator(".file-name").first().innerText();
  await record(page);
  expect(await heard(page, before)).toBe(SENTENCE);
  // They came with the recording: there is nothing yet that Undo could take back.
  expect(await page.getByRole("button", { name: "Undo" }).isDisabled()).toBe(true);
  expect(problems).toEqual([]);
}, 90_000);

test("somebody who does not want the words found can turn it off", async () => {
  const { page } = await open(browser, `${site.app}#sample=man`);
  await settled(page);
  await page.getByRole("button", { name: "Label words" }).click();
  await page.waitForTimeout(500);
  expect(await line(page).inputValue()).toBe("");
  await page.locator(".word-line").getByRole("button", { name: "Find words" }).click();
  await page.locator("[data-tier='3']").waitFor({ timeout: 40_000 });
  expect((await line(page).inputValue()).toLowerCase()).toContain("following the shore");
}, 60_000);

test("record, type what was said, correct a word", async () => {
  const { page, problems } = await open(browser, site.app, { permissions: ["microphone"] });
  await record(page);
  await line(page).waitFor();
  await settled(page);
  expect(await page.locator(".word-line").innerText()).toContain("Downloads 8.2 MB the first time.");
  await write(page, "They were following the shore of a leak.");
  const [words, phones] = (await tiers(page)) as [Tier, Tier];
  expect([words.name, phones.name]).toEqual(["words", "phones"]);
  expect(said(words)).toBe("They were following the shore of a leak.");
  expect(phones.intervals.map((v) => v[2])).toContain("IY1");
  // The silence around the words is not part of them.
  expect([words.intervals[0]![2], words.intervals.at(-1)![2]]).toEqual(["", ""]);

  await write(page, SENTENCE);
  const after = (await tiers(page)) as [Tier, Tier];
  expect(said(after[0])).toBe(SENTENCE);
  // Only the last word was aligned again.
  const last = words.intervals.findIndex((v) => v[2] === "leak.");
  expect(after[0].intervals.slice(0, last)).toEqual(words.intervals.slice(0, last));
  expect(after[1].intervals.map((v) => v[2])).toContain("EY1");
  expect(after[1].intervals.map((v) => v[2])).not.toContain("IY1");
  await page.keyboard.press("Control+z");
  await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>(".word-line textarea")!.value.endsWith("leak."));
  await page.waitForTimeout(700);
  await page.reload();
  await settled(page);
  expect(await line(page).inputValue()).toBe("They were following the shore of a leak.");
  expect(problems).toEqual([]);
}, 60_000);

describe("with a sample", () => {
  test("labels go into tiers of their own, and Undo takes both away", async () => {
    const { page } = await sample();
    const before = await tiers(page);
    await write(page, SENTENCE);
    const after = await tiers(page);
    expect(after.map((t) => t.name)).toEqual(["words", "phones", "words 2", "phones 2"]);
    expect(after.slice(0, 2)).toEqual(before);
    await page.locator("#tracks").focus();
    await page.keyboard.press("Control+z");
    expect(await tiers(page)).toEqual(before);
  }, 60_000);

  test("a boundary moved by hand stays, and the measurements of the word follow it", async () => {
    const { page } = await sample();
    await write(page, SENTENCE);
    const [, , words] = (await tiers(page)) as Tier[];
    await page.getByRole("button", { name: "Show all" }).click();
    const row = page.locator("[data-tier='2'] .tier-body canvas").first();
    const box = (await row.boundingBox())!;
    const axis = (await page.locator("[data-tier='2'] .tier-head").boundingBox())!;
    const [left, right] = [Math.max(box.x, axis.x + axis.width), (await page.locator(".overview").boundingBox())!];
    const duration = words!.intervals.at(-1)![1];
    // The picture ends where the box in the overview ends.
    const plot = await page.locator(".overview .window, .overview .visible, .overview [aria-label='Visible part']").first().boundingBox();
    const x = (t: number) => (plot?.x ?? left) + (t / duration) * (plot?.width ?? right.width);
    const shore = words!.intervals.find((v) => v[2] === "shore")!;
    const y = box.y + box.height / 2;
    await page.mouse.click(x((shore[0] + shore[1]) / 2), y);
    const end = page.getByLabel("End", { exact: true });
    expect(Number(await end.inputValue())).toBeCloseTo(shore[1], 3);
    await page.mouse.move(x(shore[1]), y);
    await page.mouse.down();
    await page.mouse.move(x(shore[1] - 0.05), y, { steps: 6 });
    // Before the mouse is let go.
    expect(Number(await end.inputValue())).toBeLessThan(shore[1] - 0.03);
    await page.mouse.up();
    const moved = Number(await end.inputValue());
    await write(page, "They are following the shore of a lake.");
    const result = (await tiers(page))[2]!;
    expect(result.intervals.find((v) => v[2] === "shore")![1]).toBeCloseTo(moved, 3);
    expect(said(result)).toBe("They are following the shore of a lake.");
  }, 60_000);

  test("only the selection", async () => {
    const { page } = await open(browser, `${site.app}#sample=man`);
    await settled(page);
    const [words] = (await tiers(page)) as Tier[];
    const lake = words!.intervals.find((v) => v[2] === "lake")!;
    await page.getByLabel("Start", { exact: true }).fill(String(lake[0]));
    await page.getByLabel("Start", { exact: true }).press("Enter");
    await page.getByLabel("End", { exact: true }).fill(String(lake[1]));
    await page.getByLabel("End", { exact: true }).press("Enter");
    await page.getByRole("button", { name: "Label words" }).click();
    await write(page, "lake");
    const own = (await tiers(page))[2]!;
    expect(said(own)).toBe("lake");
    const found = own.intervals.find((v) => v[2] === "lake")!;
    expect(found[0]).toBeGreaterThanOrEqual(lake[0] - 1e-3);
    expect(found[1]).toBeLessThanOrEqual(lake[1] + 1e-3);
  }, 60_000);

  test("silence as in Praat, if somebody wants it", async () => {
    const { page } = await sample();
    await write(page, SENTENCE);
    await choose(page, "Praat’s aligner");
    await choose(page, /as in Praat/);
    await page.waitForFunction(() => !document.querySelector(".word-line [role=status]")?.textContent);
    const words = (await tiers(page))[2]!;
    expect(words.intervals[0]![2]).toBe("They");
    expect(words.intervals.at(-1)![2]).toBe("lake.");
  }, 60_000);

  test("the Montreal Forced Aligner or Praat's, and back", async () => {
    const { page, problems } = await sample();
    await write(page, SENTENCE);
    const phones = async () => said((await tiers(page))[3]!);
    const montreal = await tiers(page);
    // The shore of the corpus' own labels, within a few hundredths of a second.
    const shore = (t: Tier) => t.intervals.find((v) => v[2] === "shore")!;
    expect(shore(montreal[2]!)[0]).toBeCloseTo(shore(montreal[0]!)[0], 1);
    expect(await phones()).toContain("EY1");
    await choose(page, "Praat’s aligner");
    expect(await phones()).toContain("eɪ");
    await choose(page, "Montreal Forced Aligner");
    expect(await tiers(page)).toEqual(montreal);
    // Another kind of English has only Praat's method.
    await page.getByLabel("Language").selectOption({ label: "English (Great Britain)" });
    await ready(page);
    expect(await phones()).not.toContain("EY1");
    await page.locator(".word-line").getByRole("button", { name: "More about words" }).click();
    expect(await page.getByRole("menuitemcheckbox", { name: "Montreal Forced Aligner" }).count()).toBe(0);
    expect(problems).toEqual([]);
  }, 60_000);

  test("a word that the dictionary lacks gets sounds, and is named", async () => {
    const { page } = await sample();
    await write(page, "They were following the shore of a zorlake.");
    const guess = page.getByText("Not in the dictionary, so the sounds are a guess:");
    await guess.waitFor();
    await page.locator(".word-line .unsure").getByRole("button", { name: "zorlake." }).click();
    const word = (await tiers(page))[2]!.intervals.find((v) => v[2] === "zorlake.")!;
    expect(Number(await page.getByLabel("Start", { exact: true }).inputValue())).toBeCloseTo(word[0], 3);
    expect((await tiers(page))[3]!.intervals.filter((v) => v[2] && v[0] >= word[0] - 1e-6 && v[1] <= word[1] + 1e-6).length).toBeGreaterThan(3);
    await write(page, SENTENCE);
    await guess.waitFor({ state: "detached" });
  }, 60_000);

  test("without the files of the Montreal Forced Aligner, Praat's method finds the boundaries and the page says so", async () => {
    const { page } = await open(browser, `${site.app}#sample=man`, { serviceWorkers: "block" });
    await page.route(/model\.data/, (r) => r.abort());
    await settled(page);
    await page.getByRole("button", { name: "Label words" }).click();
    await write(page, SENTENCE);
    await page.getByText("The Montreal Forced Aligner could not be loaded.").waitFor();
    const own = await tiers(page);
    expect(said(own[2]!)).toBe(SENTENCE);
    expect(said(own[3]!)).toContain("eɪ");
  }, 60_000);

  test("text that cannot be aligned leaves everything as it is", async () => {
    const { page } = await sample();
    await line(page).fill("   ");
    expect(await page.locator(".word-line").getByRole("button", { name: "Label words" }).isDisabled()).toBe(true);
    await page.getByRole("button", { name: "Close words" }).click();
    expect(await line(page).count()).toBe(0);
  }, 40_000);
});

test("fits a small screen with large text", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman`, { viewport: { width: 320, height: 640 }, text: 200 });
  await settled(page);
  await page.getByRole("button", { name: "Add tier" }).click();
  await page.getByRole("menuitem", { name: "Words and phones" }).click();
  await write(page, SENTENCE);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
}, 60_000);

describe("from a phone", () => {
  // Made of the same sentence: Opus in OGG, M4A and WebM, which the engine does not read but the browser does; and AMR in 3GP, which
  // needs a decoder of our own. What Android's recorder writes itself is tested in src/audio/amr.
  test.each(["phone.ogg", "phone.m4a", "phone.webm", "phone.3gp"])("%s opens, and its words are found", async (name) => {
    const { page, problems } = await open(browser, site.app, { viewport: { width: 390, height: 844 }, findWords: true });
    await openFiles(page, join(import.meta.dir, "recordings", name));
      expect(await heard(page)).toBe(SENTENCE);
    // It is opened again from what is stored.
    await page.waitForTimeout(700);
    await page.reload();
    await settled(page);
    expect(await line(page).inputValue()).toBe(SENTENCE);
    expect(problems).toEqual([]);
  }, 90_000);

  test("somebody who waits before speaking: the first word does not begin with the silence", async () => {
    const { page } = await open(browser, site.app, { viewport: { width: 390, height: 844 }, findWords: true });
    const samples = new Int16Array(await Bun.file(SAMPLE).arrayBuffer(), 44);
    const rate = new DataView(await Bun.file(SAMPLE).arrayBuffer()).getUint32(24, true);
    // Faint noise, as a microphone gives it.
    const waited = Int16Array.from({ length: 9 * rate + samples.length + 2 * rate }, (_, i) => (samples[i - 9 * rate] ?? 0) + Math.round(6 * Math.sin(i * i * 0.37)));
    const wav = new Uint8Array(44 + waited.byteLength);
    wav.set(new Uint8Array(await Bun.file(SAMPLE).arrayBuffer()).slice(0, 44));
    wav.set(new Uint8Array(waited.buffer), 44);
    new DataView(wav.buffer).setUint32(4, 36 + waited.byteLength, true);
    new DataView(wav.buffer).setUint32(40, waited.byteLength, true);
    const path = `${import.meta.dir}/../node_modules/.waited.wav`;
    await Bun.write(path, wav);
    await openFiles(page, path);
      expect(await heard(page)).toBe(SENTENCE);
    const [words] = (await tiers(page)) as Tier[];
    const they = words!.intervals.find((v) => v[2] === "They")!;
    expect(they[0]).toBeGreaterThan(9.05);
    expect(they[1]).toBeLessThan(9.5);
  }, 60_000);

  test("what the browser cannot read either is refused with a way out", async () => {
    const { page } = await open(browser, site.app);
    const path = `${import.meta.dir}/../node_modules/.nothing.m4a`;
    await Bun.write(path, "0000ftypM4A nothing that anybody could play");
    await openFiles(page, path);
    await page.getByRole("alert").waitFor();
    expect((await page.getByRole("alert").innerText()).length).toBeGreaterThan(20);
    expect(await page.getByRole("button", { name: "Record", exact: true }).isVisible()).toBe(true);
  }, 40_000);

  test("Record yourself on the start page records at once, with Parla's own recorder", async () => {
    const { page } = await open(browser, site.url, { permissions: ["microphone"], viewport: { width: 390, height: 844 }, findWords: true });
    await page.getByRole("link", { name: "Record yourself", exact: true }).click();
    await page.getByRole("timer").waitFor();
    await page.waitForFunction(() => document.querySelector("[role=timer]")!.textContent === "0:03");
    await page.getByRole("button", { name: "Stop" }).click();
      expect(await heard(page)).toContain("the shore of a lake");
  }, 90_000);
});
