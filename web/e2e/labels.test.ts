// Tools for labels and tiers, as a person uses them.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import { zipFolder } from "../src/files/zip";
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
  const s = await open(browser, `${site.app}#sample=woman`, options);
  await settled(s.page);
  return s;
};
const more = async (page: Page, name: string) => {
  await page.locator(".annotation").getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name }).or(page.getByRole("menuitemcheckbox", { name })).click();
};
const tierMenu = async (page: Page, tier: string, name: string) => {
  await page.locator(".tier-head").getByRole("button", { name: tier, exact: true }).click();
  await page.getByRole("menuitem", { name }).click();
};
const saved = async (page: Page, press: () => Promise<unknown>) => {
  const waiting = page.waitForEvent("download");
  await press();
  const d = await waiting;
  return { name: d.suggestedFilename(), bytes: new Uint8Array(await Bun.file((await d.path())!).arrayBuffer()) };
};
const textGrid = async (page: Page) => new TextDecoder().decode((await saved(page, () => page.keyboard.press("Control+s"))).bytes);
/** The labels of each tier. */
const labels = async (page: Page) =>
  (await textGrid(page)).split(/item \[\d+\]:/).slice(1).map((t) => [t.match(/name = "(.*)"/)![1]!, [...t.matchAll(/(?:text|mark) = "(.*)"/g)].map((m) => m[1]).join("|")]);
const tierNames = (page: Page) => page.locator(".tier-head").allInnerTexts();
const status = (page: Page) => page.locator(".search-pane [role=status]").innerText();

describe("find, replace, count", () => {
  test("Ctrl F, going through the matches, replacing one and all, undo", async () => {
    const { page, problems } = await sample();
    await page.keyboard.press("Control+f");
    const find = page.getByRole("searchbox", { name: "Find" });
    await find.waitFor();
    expect(await find.evaluate((e) => e === document.activeElement)).toBe(true);
    await page.getByLabel("Tier", { exact: true }).selectOption({ label: "phones" });
    await find.fill("e");
    expect(await status(page)).toBe("3 found");
    await find.press("Enter");
    expect(await status(page)).toBe("1 of 3 found");
    const start = () => page.getByLabel("Start", { exact: true }).inputValue();
    expect(await start()).toBe("0.2245");
    await find.press("Enter");
    expect(await start()).toBe("0.3745");
    await find.press("Shift+Enter");
    expect(await start()).toBe("0.2245");
    await page.getByLabel("Replace with").fill("E");
    await page.getByRole("button", { name: "Replace", exact: true }).click();
    // It goes on to the next one.
    expect(await start()).toBe("0.3745");
    expect((await labels(page))[1]![1]).toStartWith("|dh|Ey|w|er|");
    await page.getByRole("button", { name: "Replace all" }).click();
    await page.getByText("2 labels changed.").waitFor();
    const [words, phones] = await labels(page);
    expect(words![1]).toContain("were");
    expect(phones![1]).toBe("|dh|Ey|w|Er|f|aa|l|ow|ih|ng|dh|ax|sh|ao|r|ah|v|ax|l|Ey|k|");
    await page.getByRole("button", { name: "Undo", exact: true }).click();
    expect((await labels(page))[1]![1]).toContain("|er|");
    await find.press("Escape");
    expect(await page.locator(".search-pane").count()).toBe(0);
    expect(problems).toEqual([]);
  }, 40_000);

  test("whole labels, expressions and counts", async () => {
    const { page } = await sample();
    await tierMenu(page, "phones", "Find and count labels");
    const rows = page.locator(".label-counts tbody tr");
    expect(await status(page)).toBe("17 different labels");
    expect((await rows.first().innerText()).split(/\s+/)).toEqual(["ax", "2", "22"]);
    await page.getByRole("button", { name: "ey", exact: true }).click();
    expect(await page.getByLabel("Match", { exact: true }).inputValue()).toBe("whole");
    expect(await status(page)).toBe("1 of 2 found");
    await page.getByLabel("Match", { exact: true }).selectOption("expression");
    await page.getByRole("searchbox").fill("^(.)h$");
    expect(await status(page)).toBe("5 found");
    await page.getByLabel("Replace with").fill("$1_");
    await page.getByRole("button", { name: "Replace all" }).click();
    expect((await labels(page))[1]![1]).toBe("|d_|ey|w|er|f|aa|l|ow|i_|ng|d_|ax|s_|ao|r|a_|v|ax|l|ey|k|");
    await page.getByRole("searchbox").fill("(");
    expect(await status(page)).toBe("This is not a complete regular expression.");
    // Ctrl F again keeps what was typed, selected for typing over.
    await page.locator("#tracks").focus();
    await page.keyboard.press("Control+f");
    await page.waitForFunction(() => document.activeElement?.getAttribute("type") === "search");
    expect(await page.evaluate(() => getSelection()!.toString() || (document.activeElement as HTMLInputElement).value)).toBe("(");
  }, 40_000);
});

describe("tiers", () => {
  test("duplicate, remove all text, merge, and back", async () => {
    const { page } = await sample();
    await tierMenu(page, "words", "Duplicate");
    expect(await tierNames(page)).toEqual(["words", "words copy", "phones"]);
    await tierMenu(page, "words copy", "Remove all text");
    expect((await labels(page))[1]).toEqual(["words copy", "|||||||||"]);
    await tierMenu(page, "words copy", "Merge with the tier below");
    expect(await tierNames(page)).toEqual(["words", "words copy + phones"]);
    expect((await labels(page))[1]![1]).toBe("|dh|ey|w|er|f|aa|l|ow|ih|ng|dh|ax|sh|ao|r|ah|v|ax|l|ey|k|");
    await tierMenu(page, "words", "Merge with the tier below");
    expect((await labels(page))[0]![1]).toStartWith("|They dh|They ey|were w|were er|following f|");
    for (let i = 0; i < 4; i++) await page.getByRole("button", { name: "Undo", exact: true }).click();
    expect(await tierNames(page)).toEqual(["words", "phones"]);
    expect(await page.getByRole("button", { name: "Undo", exact: true }).isDisabled()).toBe(true);
  }, 40_000);

  test("one boundary goes to a zero crossing with the one above it, and the selection too", async () => {
    const { page } = await sample();
    const times = async () => (await textGrid(page)).split(/item \[\d+\]:/).slice(1).map((t) => [...t.matchAll(/xmax = ([\d.]+)/g)].map((m) => Number(m[1])));
    const before = await times();
    // The end of "They" is also that of "ey".
    await page.getByLabel("Start", { exact: true }).fill("0.287");
    await page.getByLabel("Start", { exact: true }).press("Enter");
    await page.getByLabel("End", { exact: true }).fill("0.287");
    await page.getByLabel("End", { exact: true }).press("Enter");
    await more(page, "Move boundary to zero crossing");
    await page.waitForFunction(() => !document.querySelector<HTMLButtonElement>("button[aria-label=Undo]")!.disabled);
    const [words, phones] = await times();
    const at = words!.findIndex((t, i) => t !== before[0]![i]);
    expect(words!.filter((t, i) => t !== before[0]![i]).length).toBe(1);
    expect(Math.abs(words![at]! - 0.287)).toBeLessThan(0.01);
    expect(phones).toContain(words![at]!);
  }, 40_000);
});

describe("symbols", () => {
  test("typed codes, the chart, and codes in a file", async () => {
    const { page, problems } = await sample();
    await page.locator(".tier-body").nth(1).dblclick({ position: { x: 640, y: 10 } });
    const editor = page.locator(".label-editor");
    await editor.waitFor();
    await page.keyboard.type("a\\shb");
    expect(await editor.inputValue()).toBe("aʃb");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Enter");
    await more(page, "Phonetic symbols");
    // Without an open label, at the end of the current one; then where the cursor is.
    await page.getByRole("button", { name: "velar nasal" }).click();
    await page.waitForFunction(() => document.querySelector<HTMLInputElement>(".label-editor")?.value === "aʃbŋ");
    await page.keyboard.press("Home");
    await page.getByRole("button", { name: "primary stress" }).click();
    await page.getByRole("button", { name: "nasalised" }).click();
    expect(await editor.inputValue()).toBe("ˈ̃aʃbŋ");
    await page.keyboard.press("Enter");
    const plain = await textGrid(page);
    expect(plain).toContain('"ˈ̃aʃbŋ"');
    const coded = await saved(page, async () => {
      await page.getByRole("button", { name: "Export" }).click();
      await page.getByRole("menuitem", { name: "TextGrid with Praat’s codes" }).click();
    });
    expect(new TextDecoder().decode(coded.bytes)).toContain('"\\\'1\\~^a\\shb\\ng"');
    // The file with codes, opened again: symbols, and Undo shows the codes.
    await page.evaluate(({ name, text }) => {
      const t = new DataTransfer();
      t.items.add(new File([text], name));
      dispatchEvent(new DragEvent("drop", { dataTransfer: t, bubbles: true, cancelable: true }));
    }, { name: coded.name, text: new TextDecoder().decode(coded.bytes) });
    await page.getByText("codes in 1 label were read as symbols").waitFor();
    expect((await labels(page))[3]![1]).toContain("ˈ̃aʃbŋ");
    await page.getByRole("button", { name: "Undo", exact: true }).click();
    expect((await labels(page))[3]![1]).toContain("\\sh");
    expect(problems).toEqual([]);
  }, 40_000);
});

test("pauses: a tier that follows the settings, in one step; both ways to find them", async () => {
  const { page, problems } = await sample();
  await page.locator(".annotation").getByRole("button", { name: "Add tier" }).click();
  await page.getByRole("menuitem", { name: "Pauses" }).click();
  const pane = page.locator(".pauses");
  const found = () => pane.locator("[role=status]").innerText();
  await page.waitForFunction(() => /pause/.test(document.querySelector(".pauses [role=status]")?.textContent ?? ""));
  expect(await tierNames(page)).toEqual(["words", "phones", "pauses"]);
  const first = await found();
  await pane.getByLabel("Shortest pause").fill("0.01");
  await pane.getByLabel("Shortest pause").press("Enter");
  await pane.getByLabel("Threshold").fill("-15");
  await pane.getByLabel("Threshold").press("Enter");
  await page.waitForFunction((t) => document.querySelector(".pauses [role=status]")!.textContent !== t, first);
  await pane.getByLabel("Label of pauses").fill("#");
  await page.waitForTimeout(300);
  expect(await tierNames(page)).toEqual(["words", "phones", "pauses"]);
  expect((await labels(page))[2]![1]).toStartWith("#|sounding|#");
  await pane.getByLabel("Find", { exact: true }).selectOption({ label: "Speech in noise" });
  await page.waitForTimeout(800);
  expect((await labels(page))[2]![1]).toContain("speech");
  await page.getByRole("button", { name: "Close pauses" }).click();
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  expect(await tierNames(page)).toEqual(["words", "phones"]);
  expect(problems).toEqual([]);
}, 40_000);

test("labelled parts as files, all or those that were looked for", async () => {
  const { page } = await sample();
  await page.keyboard.press("Control+f");
  await page.getByLabel("Tier", { exact: true }).selectOption({ label: "phones" });
  await page.getByRole("searchbox").fill("ey");
  const { name, bytes } = await saved(page, () => page.getByRole("button", { name: "Save 2 parts as WAV and TextGrid" }).click());
  expect(name).toBe("sentence_woman parts.zip");
  const folder = await zipFolder(new Blob([bytes as Uint8Array<ArrayBuffer>]), name);
  expect((await folder.list()).map((f) => f.path)).toEqual(["sentence_woman 1 ey.wav", "sentence_woman 1 ey.TextGrid", "sentence_woman 2 ey.wav", "sentence_woman 2 ey.TextGrid"]);
  const grid = await (await folder.read("sentence_woman 2 ey.TextGrid")).text();
  expect(grid).toContain('text = "lake"');
  expect(Number(grid.match(/xmax = ([\d.]+)/)![1])).toBeCloseTo(0.15, 9);
  await page.getByRole("searchbox").fill("");
  await page.getByRole("button", { name: "Save 21 parts as WAV and TextGrid" }).waitFor();
}, 40_000);

test("everything about labels fits a small screen with large text", async () => {
  const { page } = await sample({ viewport: { width: 320, height: 690 }, hasTouch: true, isMobile: true, text: 200 });
  const wide = () =>
    page.evaluate(() =>
      [...document.querySelectorAll("button, input, select, h3, .content")]
        .filter((e) => !e.closest(".table-scroll, .sideways, .hidden"))
        .filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5 || e.getBoundingClientRect().left < -0.5 || (e.matches(".content") && e.scrollWidth > e.clientWidth))
        .map((e) => e.getAttribute("aria-label") ?? e.textContent),
    );
  expect(await wide()).toEqual([]);
  await more(page, "Phonetic symbols");
  await more(page, "Find and count labels");
  await page.waitForTimeout(200);
  expect(await wide()).toEqual([]);
}, 40_000);
