// The app with the real engine, in a real browser. Run `bun run build` first.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { cp, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { writeServiceWorker } from "../scripts/service-worker";
import { AUDIO, DIST, type Session, launch, open, openFiles, openSettings, serve, settled } from "./harness";

let browser: Browser;
let site: ReturnType<typeof serve>;
beforeAll(async () => {
  site = serve();
  browser = await launch();
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site?.stop();
});

const value = (page: Page, label: string) =>
  page.locator(".measurements tr", { has: page.getByRole("rowheader", { name: label, exact: true }) }).first().locator("td").first().innerText();
const field = (page: Page, label: string) => page.getByLabel(label, { exact: true }).first();
async function drag(page: Page, from: number, to: number, y = 0.3): Promise<void> {
  const box = (await page.locator("#tracks canvas").first().boundingBox())!;
  const all = (await page.locator("#tracks").boundingBox())!;
  await page.mouse.move(box.x + box.width * from, all.y + all.height * y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * to, all.y + all.height * y, { steps: 8 });
  await page.mouse.up();
}
async function download(page: Page, act: () => Promise<void>): Promise<{ name: string; bytes: Uint8Array }> {
  const waiting = page.waitForEvent("download");
  await act();
  const d = await waiting;
  return { name: d.suggestedFilename(), bytes: await Bun.file((await d.path())!).bytes() };
}
const exportItem = (page: Page, name: string | RegExp) =>
  download(page, async () => {
    await page.getByRole("button", { name: "Export" }).click();
    await page.getByRole("menuitem", { name }).first().click();
  });
const text = (b: Uint8Array) => new TextDecoder().decode(b);

async function opened(...files: string[]): Promise<Session> {
  const s = await open(browser, site.app);
  await openFiles(s.page, ...files);
  await settled(s.page);
  return s;
}

describe("analyze", () => {
  test("a recording shows its measurements without errors", async () => {
    const { page, problems } = await opened("sentence_male.wav");
    expect(await page.locator(".measurements h2").innerText()).toBe("Whole recording");
    expect(await field(page, "Duration").inputValue()).toBe("4.1512");
    for (const label of ["Mean", "Median", "Minimum", "Maximum", "HNR, voiced parts", "Mean, without silence", "CPPS", "Jitter (local)", "Shimmer (local)"]) {
      expect(Number((await value(page, label)).replace("−", "-"))).toBeFinite();
    }
    expect(await page.locator("[role=alert]").count()).toBe(0);
    // Without the lines over it, the spectrogram has light and dark parts.
    await page.getByLabel("Pitch", { exact: true }).uncheck();
    await page.getByLabel("Formants", { exact: true }).uncheck();
    await page.waitForTimeout(200);
    const shades = await page.locator(".spectrogram-track canvas").evaluate((c: HTMLCanvasElement) => {
      const { data } = c.getContext("2d")!.getImageData(c.width / 4, 20, c.width / 2, c.height - 40);
      const share = (dark: boolean) => data.filter((v, i) => i % 4 === 0 && (dark ? v < 80 : v > 200)).length / (data.length / 4);
      return [share(true), share(false)];
    });
    for (const s of shades) expect(s).toBeGreaterThan(0.02);
    expect(problems).toEqual([]);
  }, 30_000);

  test("dragging selects, typing changes the selection, undo leaves it alone", async () => {
    const { page } = await opened("voice_low.wav");
    await drag(page, 0.3, 0.5);
    await settled(page);
    expect(await page.locator(".measurements h2").innerText()).toBe("Selection");
    await field(page, "Start").fill("0.2");
    await field(page, "Start").press("Enter");
    await field(page, "End").fill("0.8");
    await field(page, "End").press("Enter");
    await settled(page);
    expect(await field(page, "Duration").inputValue()).toBe("0.6000");
    // Praat 7.0.04 for the same range (e2e/praat.test.ts compares all of them).
    expect(await value(page, "Mean")).toBe("109.1");
  }, 30_000);

  test("zooming does not change a number", async () => {
    const { page } = await opened("voice_low.wav");
    const before = await page.locator(".measurements").innerText();
    for (let i = 0; i < 4; i++) await page.getByRole("button", { name: "Zoom in" }).click();
    await settled(page);
    expect(await page.locator(".measurements").innerText()).toBe(before);
  }, 30_000);

  test("a setting applies at once, and undo brings the old value back", async () => {
    const { page } = await opened("voice_low.wav");
    const before = await value(page, "Minimum");
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Pitch" }).click();
    const floor = page.locator(".settings details[open]").getByLabel("Pitch floor");
    await floor.fill("110");
    await page.waitForFunction((b) => document.querySelector(".measurements .values tr:nth-child(4) td")!.textContent !== b, before);
    await page.locator("#tracks").focus();
    await page.keyboard.press("Control+z");
    await settled(page);
    expect(await value(page, "Minimum")).toBe(before);
    expect(await floor.inputValue()).toBe("50");
  }, 30_000);

  test("the speaker setting is the formant ceiling", async () => {
    const { page } = await opened("voice_low.wav");
    await page.getByLabel("Speaker").selectOption("child");
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Formants" }).click();
    expect(await page.getByLabel("Formant ceiling").inputValue()).toBe("8000");
  }, 30_000);

  test("work saved when the fit method of CPPS was a check box opens with the same method", async () => {
    const { page } = await opened("voice_low.wav");
    const cpps = await value(page, "CPPS");
    await page.waitForTimeout(700);
    await page.evaluate(
      () =>
        new Promise<void>((done) => {
          const r = indexedDB.open("parla", 1);
          r.onsuccess = () => {
            const t = r.result.transaction("work", "readwrite");
            const all = t.objectStore("work").getAll();
            all.onsuccess = () => {
              const [work] = all.result;
              const { fit, interpolation, ...rest } = work.doc.settings.cpps;
              work.doc.settings.cpps = { ...rest, robustFit: false };
              t.objectStore("work").put(work);
            };
            t.oncomplete = () => done();
          };
        }),
    );
    await page.reload();
    await settled(page);
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "CPPS" }).click();
    const fit = page.getByLabel("Fit method");
    expect(await fit.inputValue()).toBe("leastSquares");
    expect(await page.getByLabel("Peak interpolation").inputValue()).toBe("parabolic");
    expect(await value(page, "CPPS")).not.toBe(cpps);
    await fit.selectOption({ label: "Robust slow" });
    await settled(page);
    expect(await value(page, "CPPS")).toBe(cpps);
  }, 30_000);
});

describe("tracking, window shapes and the long-term average", () => {
  test("tracked formants are lines, and only they are measured; silence is refused with the reason", async () => {
    const { page, problems } = await opened("sentence_female.wav");
    const before = await page.locator(".values.columns tbody").innerText();
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Formants" }).click();
    expect(await page.getByLabel("Reference F1").count()).toBe(0);
    await page.getByLabel("Tracks").selectOption("3");
    await page.waitForFunction(() => /F4\s*–/.test(document.querySelector<HTMLElement>(".values.columns tbody")!.innerText));
    await settled(page);
    expect(await page.getByLabel("Reference F3").inputValue()).toBe("2750");
    expect(await page.getByLabel("Reference F4").count()).toBe(0);
    expect(text((await exportItem(page, "Formant tracks")).bytes).split("\r\n")[0]).toContain("time_s,f1_hz,b1_hz,f2_hz,b2_hz,f3_hz,b3_hz");
    await page.getByRole("button", { name: "Undo" }).click();
    await page.waitForFunction((b) => document.querySelector<HTMLElement>(".values.columns tbody")!.innerText === b, before);
    expect(problems).toEqual([]);

    const quiet = await opened("silence.wav");
    await openSettings(quiet.page);
    await quiet.page.locator(".settings summary", { hasText: "Formants" }).click();
    await quiet.page.getByLabel("Tracks").selectOption("3");
    await quiet.page.locator(".track-error").waitFor();
    expect(await quiet.page.locator(".track-error").innerText()).toContain("tracked");
  }, 40_000);

  test("all formants that were found stay behind the lines as gray dots, also where tracking is refused", async () => {
    const { page, problems } = await opened("sentence_female.wav");
    for (const layer of ["Spectrogram", "Pitch"]) await page.getByLabel(layer, { exact: true }).uncheck();
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Formants" }).click();
    /** Pixels in the colours of the lines and of the dots, from one frequency to another. */
    const seen = async (from: number, to: number) => {
      await settled(page);
      return page.evaluate(([from, to]) => {
        const canvas = [...document.querySelectorAll("canvas")].sort((a, b) => b.clientHeight - a.clientHeight)[0]!;
        const scale = canvas.width / canvas.clientWidth;
        const [left, right] = [70 * scale, canvas.width - 60 * scale];
        const y = (hz: number) => Math.round(canvas.height * (1 - hz / 5000));
        const { data } = canvas.getContext("2d")!.getImageData(left, y(to!), right - left, y(from!) - y(to!));
        const near = (i: number, [r, g, b]: number[]) => Math.abs(data[i]! - r!) + Math.abs(data[i + 1]! - g!) + Math.abs(data[i + 2]! - b!) < 24;
        const found = { orange: 0, gray: 0 };
        for (let i = 0; i < data.length; i += 4) {
          if (near(i, [0xd1, 0x4a, 0])) found.orange++;
          else if (near(i, [0x59, 0x5e, 0x68])) found.gray++;
        }
        return found;
      }, [from, to]);
    };
    const tracks = (n: string) => page.getByLabel("Tracks").selectOption(n);
    const none = await seen(100, 4900);
    expect(none.orange).toBeGreaterThan(200);
    expect(none.gray).toBe(0);

    await tracks("3");
    await page.waitForFunction(() => /F4\s*–/.test(document.querySelector<HTMLElement>(".values.columns tbody")!.innerText));
    const all = await seen(100, 4900);
    expect(all.orange).toBeGreaterThan(200);
    expect(all.gray).toBeGreaterThan(200);
    // Above the third line there are only dots.
    const high = await seen(4000, 4900);
    expect(high.gray).toBeGreaterThan(50);
    expect(high.orange).toBeLessThan(high.gray / 5);

    await page.getByLabel("Speaker").selectOption("automatic");
    await page.waitForTimeout(800);
    const automatic = await seen(100, 4900);
    expect(automatic.orange).toBeGreaterThan(200);
    expect(automatic.gray).toBeGreaterThan(200);
    await page.getByLabel("Speaker").selectOption("female");

    // Some frames have fewer than five.
    await tracks("5");
    await page.locator(".track-error").waitFor();
    expect(await page.locator(".track-error").innerText()).toContain("5 formants cannot be tracked");
    const refused = await seen(100, 4900);
    expect(refused.gray).toBeGreaterThan(200);
    expect(refused.orange).toBe(0);

    await tracks("0");
    await page.locator(".track-error").waitFor({ state: "detached" });
    expect(await seen(100, 4900)).toEqual(none);
    expect(problems).toEqual([]);
  }, 40_000);

  test("each window shape gives another picture", async () => {
    const { page, problems } = await opened("voice_low.wav");
    for (const layer of ["Pitch", "Formants"]) await page.getByLabel(layer, { exact: true }).uncheck();
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Spectrogram" }).click();
    const shapes = await page.getByLabel("Window shape").locator("option").allInnerTexts();
    expect(shapes).toEqual(["Gaussian", "Square", "Hamming", "Bartlett", "Welch", "Hanning"]);
    const pictures = new Set<string>();
    for (const shape of shapes) {
      await page.getByLabel("Window shape").selectOption({ label: shape });
      await page.waitForTimeout(700);
      pictures.add(await page.locator(".spectrogram-track canvas").first().evaluate((c: HTMLCanvasElement) => c.toDataURL()));
    }
    expect(pictures.size).toBe(6);
    expect(problems).toEqual([]);
  }, 40_000);

  test("the long-term average has bands of the chosen width", async () => {
    const { page } = await opened("voice_low.wav");
    await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
    const bands = async () => text((await exportItem(page, "Long-term average")).bytes).trim().split("\r\n").length - 1;
    await page.getByLabel("Type", { exact: true }).selectOption({ label: "Long-term average" });
    await page.getByRole("img", { name: /^Long-term average/ }).waitFor();
    expect(await bands()).toBe(221);
    await page.getByLabel("Bandwidth", { exact: true }).fill("441");
    await page.getByLabel("Bandwidth", { exact: true }).press("Enter");
    await page.waitForTimeout(500);
    expect(await bands()).toBe(50);
    expect(await page.getByRole("rowheader", { name: "Skewness" }).count()).toBe(0);
  }, 40_000);
});

describe("annotation", () => {
  test("Enter makes a labelled interval; Tab moves on; undo and a reload keep the work", async () => {
    const { page } = await opened("sentence_male.wav");
    await drag(page, 0.2, 0.3);
    await page.keyboard.press("Enter");
    await page.keyboard.type("nɔɹθ");
    await page.keyboard.press("Enter");
    const position = page.locator("#position");
    expect(await position.innerText()).toContain("Tier 1, label nɔɹθ");
    await page.keyboard.press("Tab");
    expect(await position.innerText()).toContain("label empty");
    await page.keyboard.press("Shift+Tab");
    expect(await position.innerText()).toContain("label nɔɹθ");
    await page.waitForTimeout(700);
    await page.reload();
    await settled(page);
    const { name, bytes } = await exportItem(page, /^TextGrid Ctrl/);
    expect(name).toBe("sentence_male.TextGrid");
    expect(text(bytes)).toContain('text = "nɔɹθ"');
    expect(text(bytes).match(/intervals \[/g)?.length).toBe(3);
  }, 30_000);

  test("a boundary can be dragged, removed and restored", async () => {
    const { page } = await opened("sentence_male.wav");
    await drag(page, 0.3, 0.3);
    await page.keyboard.press("Enter");
    const count = async () => text((await exportItem(page, /^TextGrid Ctrl/)).bytes).match(/xmin = [\d.]+/g)!.map((x) => Number(x.slice(7)));
    const [, , , start] = await count();
    const body = (await page.locator(".tier-body").boundingBox())!;
    const y = body.y + body.height / 2;
    await page.mouse.move(body.x + body.width * 0.3, y);
    await page.mouse.down();
    await page.mouse.move(body.x + body.width * 0.4, y, { steps: 6 });
    await page.mouse.up();
    const [, , , moved] = await count();
    expect(moved!).toBeGreaterThan(start! + 0.3);
    await page.keyboard.press("Delete");
    expect((await count()).length).toBe(3);
    await page.keyboard.press("Control+z");
    await page.keyboard.press("Control+z");
    expect((await count())[3]).toBe(start!);
  }, 30_000);
});

describe("export", () => {
  test("tables, sound, picture and script", async () => {
    const { page, problems } = await opened("voice_low.wav");
    const measurements = await exportItem(page, "Measurements");
    expect(text(measurements.bytes).split("\r\n")[0]).toContain("file,start_s,end_s,duration_s,pitch_mean_hz");
    const pitch = await exportItem(page, "Pitch track");
    expect(text(pitch.bytes).split("\r\n").length).toBeGreaterThan(100);
    expect((await exportItem(page, "Formant tracks")).name).toBe("voice_low formants.csv");
    const wav = await exportItem(page, "Sound");
    expect(text(wav.bytes.slice(0, 4))).toBe("RIFF");
    const png = await exportItem(page, "Picture");
    expect([...png.bytes.slice(1, 4)]).toEqual([0x50, 0x4e, 0x47]);
    expect(text((await exportItem(page, "Praat script")).bytes)).toContain("To Pitch (filtered autocorrelation): 0, 50, 800");
    expect(problems).toEqual([]);
  }, 40_000);
});

describe("playback", () => {
  test("Space plays the selection, moves the playhead and stops", async () => {
    const { page } = await opened("voice_low.wav");
    await drag(page, 0.1, 0.9);
    await page.keyboard.press("Space");
    await page.waitForSelector(".playhead:not([hidden])");
    const at = () => page.locator(".playhead").evaluate((e) => new DOMMatrix(getComputedStyle(e).transform).e, undefined, { timeout: 1000 });
    const first = await at();
    await page.waitForTimeout(150);
    expect(await at()).toBeGreaterThan(first);
    await page.waitForSelector(".playhead", { state: "detached", timeout: 3000 });
    await page.keyboard.press("Space");
    await page.waitForSelector(".playhead:not([hidden])");
    await page.keyboard.press("Escape");
    expect(await page.locator(".playhead").count()).toBe(0);
  }, 30_000);
});

describe("menus", () => {
  test("arrow keys move in an open menu; Escape closes it and leaves the selection", async () => {
    const { page } = await opened("voice_low.wav");
    await field(page, "End").fill("0.5");
    await field(page, "End").press("Enter");
    const button = page.getByRole("button", { name: "Export" });
    await button.focus();
    await page.keyboard.press("Enter");
    const at = (name: string) => page.waitForFunction((n) => document.activeElement?.textContent === n, name, { timeout: 2000 });
    await at("Measurements (CSV)");
    await page.keyboard.press("ArrowDown");
    await at("Pitch track (CSV)");
    await page.keyboard.press("Escape");
    expect(await page.getByRole("menu").count()).toBe(0);
    await at("Export");
    expect(await field(page, "End").inputValue()).toBe("0.5000");
  }, 30_000);
});

describe("edit pitch and duration", () => {
  test("shift, stretch, save and undo", async () => {
    const { page, problems } = await opened("voice_low.wav");
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByRole("button", { name: "Simplify" }).click();
    await page.getByLabel("Shift pitch, semitones").fill("12");
    await page.getByRole("button", { name: "Shift pitch" }).click();
    await page.getByRole("button", { name: "Set duration", exact: true }).click();
    const wav = await download(page, () => page.getByRole("button", { name: "Save result as WAV" }).click());
    expect(wav.name).toBe("voice_low edited.wav");
    const path = `${import.meta.dir}/voice_low edited.wav`;
    await Bun.write(path, wav.bytes);
    await page.getByRole("button", { name: "Play result" }).click();
    await page.waitForSelector(".playhead:not([hidden])");
    await page.keyboard.press("Escape");
    // The result is one octave higher and half as long again.
    await page.getByRole("button", { name: "Analyze" }).click();
    await settled(page);
    const before = Number(await value(page, "Median"));
    await openFiles(page, path);
    await Bun.file(path).delete();
    await page.waitForFunction(() => document.querySelector(".file-name")?.textContent?.includes("edited"));
    await settled(page);
    expect(Number(await field(page, "Duration").inputValue())).toBeCloseTo(2.4, 1);
    expect(Number(await value(page, "Median")) / before).toBeCloseTo(2, 1);
    expect(problems).toEqual([]);
  }, 40_000);
});

describe("formant ceilings and linear prediction", () => {
  const frames = async (page: Page) => {
    const { bytes } = await download(page, async () => {
      await page.getByRole("button", { name: "Export" }).click();
      await page.getByRole("menuitem", { name: "Formant tracks" }).click();
    });
    return new TextDecoder().decode(bytes).trim().split("\r\n").map((l) => l.split(","));
  };
  test("the automatic ceiling, a choice by hand, and back", async () => {
    const { page, problems } = await opened("sentence_female.wav");
    await page.getByLabel("Speaker").selectOption("automatic");
    await page.getByText(/^Ceilings \d+ to \d+ Hz$/).waitFor({ timeout: 10_000 });
    await settled(page);
    const found = await frames(page);
    expect(found[0]!.at(-1)).toBe("ceiling_hz");
    expect(new Set(found.slice(1).map((r) => r.at(-1))).size).toBeGreaterThan(2);
    for (const [label, v] of [["End", "0.9"], ["Start", "0.6"]] as const) {
      await page.getByLabel(label, { exact: true }).fill(v);
      await page.getByLabel(label, { exact: true }).press("Enter");
    }
    await page.getByRole("button", { name: "Ceiling for this selection" }).click();
    await page.locator(".ceilings label", { hasText: "6390" }).click();
    await page.getByText("Ceiling 6390 Hz").waitFor();
    // A speaker is a fixed ceiling, and takes back what was chosen relative to another one.
    await page.getByLabel("Speaker").selectOption("male");
    expect(await page.getByText("chosen by hand").count()).toBe(0);
    await page.getByRole("button", { name: "Undo" }).first().click();
    await page.getByText("chosen by hand").waitFor();
    await page.getByRole("button", { name: "Undo all" }).click();
    expect(await page.getByLabel("Speaker").inputValue()).toBe("automatic");
    await page.waitForFunction(() => !document.querySelector(".measurements")!.textContent!.includes("Ceiling 6390 Hz"));
    expect(problems).toEqual([]);
  }, 40_000);

  test("linear prediction at a cursor, its order, its files and the voice source", async () => {
    const { page, problems } = await opened("sentence_male.wav");
    await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
    await page.getByLabel("Type", { exact: true }).selectOption("prediction");
    await page.getByText("Select a part, or place the cursor").waitFor();
    await page.locator("#tracks").click({ position: { x: 400, y: 60 } });
    await page.locator(".tract").waitFor();
    const rows = page.locator(".measurements details tbody tr");
    const five = await rows.count();
    expect(five).toBeGreaterThan(2);
    await page.getByLabel("Prediction order").fill("16");
    await page.getByLabel("Prediction order").press("Enter");
    await page.waitForFunction((n) => document.querySelectorAll(".measurements details tbody tr").length > n, five);
    const wav = await download(page, () => page.getByRole("button", { name: "Save voice source as WAV" }).click());
    expect(wav.name).toBe("sentence_male voice source.wav");
    expect(new TextDecoder().decode(wav.bytes.slice(0, 4))).toBe("RIFF");
    expect(problems).toEqual([]);
  }, 40_000);
});

describe("edit formants", () => {
  const medians = (page: Page) => page.locator(".formant-medians input").evaluateAll((all) => all.map((e) => Number((e as HTMLInputElement).value)));
  const originals = (page: Page) => page.locator(".formant-medians .original").allInnerTexts().then((all) => all.map(Number));
  const labelled = async () => {
    const s = await open(browser, `${site.app}#sample=woman&formants`);
    await s.page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
    const row = (await s.page.locator(".tier-body").nth(1).boundingBox())!;
    // "ey" of "lake", 1.7745 to 1.9245 s.
    const plot = await s.page.evaluate(() => [5.4, 4].map((x) => x * 0.75 * parseFloat(getComputedStyle(document.documentElement).fontSize))) as [number, number];
    const x = (t: number) => row.x + plot[0] + ((row.width - plot[0] - plot[1]) * t) / 2.1351;
    await s.page.mouse.click(x(1.85), row.y + row.height / 2);
    await s.page.waitForFunction(() => document.querySelector(".measurements h2")?.textContent === "Selection");
    return { ...s, x };
  };
  const type = async (page: Page, n: number, hz: number) => {
    await page.getByLabel(`New F${n}, Hz`).fill(String(hz));
    await page.getByLabel(`New F${n}, Hz`).press("Enter");
    await page.waitForFunction(([n, hz]) => document.querySelector<HTMLInputElement>(`.formant-medians tr:nth-child(${n}) input`)?.value === String(hz), [n, hz] as const);
  };

  test("a label selects a vowel; typed formants are reached; undo, simplify and reset", async () => {
    const { page, problems } = await labelled();
    const before = await originals(page);
    expect(await medians(page)).toEqual(before);
    await type(page, 1, 330);
    await type(page, 2, 2850);
    expect(await medians(page)).toEqual([330, 2850, ...before.slice(2)]);
    expect(await originals(page)).toEqual(before);
    await page.getByRole("button", { name: "Undo" }).click();
    expect(await medians(page)).toEqual([330, ...before.slice(1)]);
    // The settings of the analysis belong to the points.
    expect(await page.getByLabel("Speaker").count()).toBe(0);
    await page.getByRole("button", { name: "Simplify" }).click();
    await page.getByRole("button", { name: "Play result" }).click();
    await page.waitForSelector(".playhead:not([hidden])");
    // Escape would also deselect if this short sound had ended before.
    await page.waitForSelector(".playhead", { state: "detached" });
    await page.getByRole("button", { name: "Reset formants" }).click();
    expect(await medians(page)).toEqual(before);
    expect(await page.getByLabel("Speaker").inputValue()).toBe("female");
    expect(problems).toEqual([]);
  }, 40_000);

  test("what the result measures is shown once it is made, for the points and the selection that it is about", async () => {
    const { page, problems, x } = await labelled();
    const measured = () => page.locator(".formant-medians .measured").allInnerTexts();
    const nothing = ["", "", "", "", ""];
    await type(page, 1, 330);
    expect(await measured()).toEqual(nothing);
    await page.getByRole("button", { name: "Play result" }).click();
    await page.waitForFunction(() => document.querySelector(".measured")?.textContent !== "");
    const first = await measured();
    expect(Math.abs(Number(first[0]) - 330)).toBeLessThan(75);
    expect(first.slice(1).every((v) => Number(v) > 1000)).toBe(true);
    // Another edit: this result is no longer the one on the screen.
    await type(page, 2, 2850);
    expect(await measured()).toEqual(nothing);
    await page.getByRole("button", { name: "Undo" }).click();
    await page.getByRole("button", { name: "Play result" }).click();
    await page.waitForFunction((v) => document.querySelector(".measured")?.textContent === v, first[0]!);
    // Another selection of the same result, "ey" with half of the voiceless "k".
    expect(await page.getByText("to move its formants").count()).toBe(0);
    const row = (await page.locator(".tier-body").nth(1).boundingBox())!;
    await page.mouse.click(x(2), row.y + row.height / 2);
    await page.getByText("Voiceless: select a vowel to move its formants.").waitFor();
    await page.waitForFunction((v) => !["", v].includes(document.querySelector(".measured")!.textContent!), first[0]!);
    expect(problems).toEqual([]);
  }, 40_000);

  test("a formant dragged in the selection moves there only, in one step; keys do the same", async () => {
    const { page, x } = await labelled();
    const before = await originals(page);
    const box = (await page.locator(".formant-track").boundingBox())!;
    // Near its middle F1 is close to its median.
    await page.mouse.move(x(1.85), box.y + box.height * (1 - before[0]! / 5500));
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) await page.mouse.move(x(1.85), box.y + box.height * (1 - (before[0]! + 20 * i) / 5500));
    await page.mouse.up();
    await page.waitForFunction((least) => Number(document.querySelector<HTMLInputElement>(".formant-medians input")!.value) > least, before[0]! + 100);
    const raised = await medians(page);
    expect(raised.slice(1)).toEqual(before.slice(1));
    await page.locator("#tracks").focus();
    await page.keyboard.press("ArrowDown");
    await page.waitForFunction((most) => Number(document.querySelector<HTMLInputElement>(".formant-medians input")!.value) < most, raised[0]!);
    expect((await medians(page))[0]! / raised[0]!).toBeWithin(0.94, 0.97);
    await page.getByRole("button", { name: "Undo" }).click();
    expect(await medians(page)).toEqual(raised);
    await page.getByRole("button", { name: "Undo" }).click();
    expect(await medians(page)).toEqual(before);
  }, 40_000);

  test("a result that is too loud is announced; zoomed out, a drag selects and moves nothing", async () => {
    // The sentence at full scale, nine times.
    const source = Buffer.from(await Bun.file(`${import.meta.dir}/../samples/sentence_woman.wav`).arrayBuffer());
    const data = source.indexOf("data") + 8;
    const sound = new Int16Array(source.buffer.slice(source.byteOffset + data, source.byteOffset + data + 2 * 34160));
    const peak = sound.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
    const all = Buffer.from(Int16Array.from({ length: 9 * sound.length }, (_, i) => (sound[i % sound.length]! * 32000) / peak).buffer);
    const head = Buffer.from(source.subarray(0, data));
    head.writeUInt32LE(all.length + data - 8, 4);
    head.writeUInt32LE(all.length, data - 4);
    const path = `${import.meta.dir}/loud.wav`;
    await Bun.write(path, Buffer.concat([head, all]));
    const { page } = await open(browser, site.app);
    await openFiles(page, path);
    await Bun.file(path).delete();
    await settled(page);
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByLabel("Edit", { exact: true }).selectOption("formants");
    await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
    const box = (await page.locator(".formant-track").boundingBox())!;
    await page.mouse.move(box.x + box.width * 0.3, box.y + box.height * 0.9);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.7, { steps: 5 });
    await page.mouse.up();
    expect(await page.locator(".measurements h2").innerText()).toBe("Selection");
    expect(await page.getByRole("button", { name: "Undo" }).isDisabled()).toBe(true);
    await page.keyboard.press("Escape");
    await page.getByLabel("Scale all, factor").fill("1.2");
    await page.getByRole("button", { name: "Scale all" }).click();
    await page.getByRole("button", { name: "Play result" }).click();
    await page.getByText(/The result is \d+\.\d dB louder than a WAV file can hold/).waitFor();
  }, 40_000);

  test("the work is there again after a reload, with the settings of its analysis", async () => {
    const { page } = await labelled();
    await type(page, 1, 330);
    await page.waitForTimeout(800);
    await page.goto(site.app);
    await settled(page);
    await page.getByLabel("Speaker").selectOption("male");
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByLabel("Edit", { exact: true }).selectOption("formants");
    await page.getByLabel("Start").fill("1.7745");
    await page.getByLabel("Start").press("Enter");
    await page.getByLabel("End").fill("1.9245");
    await page.getByLabel("End").press("Enter");
    await page.waitForFunction(() => document.querySelector<HTMLInputElement>(".formant-medians input")?.value === "330");
    expect(await page.locator(".measurements").innerText()).toContain("a ceiling of 5500 Hz");
  }, 40_000);
});

describe("dragging points", () => {
  test("a point moves alone; selected points move together; one gesture is one undo step", async () => {
    const { page } = await opened("sentence_male.wav");
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await page.getByRole("button", { name: "Simplify" }).click();
    await page.waitForTimeout(300);
    const stored = (): Promise<{ time: number; value: number }[]> =>
      page.waitForTimeout(600).then(() =>
        page.evaluate(
          () =>
            new Promise((done) => {
              const r = indexedDB.open("parla", 1);
              r.onsuccess = () => {
                const all = r.result.transaction("work").objectStore("work").getAll();
                all.onsuccess = () => done(all.result[0].doc.pitchPoints);
              };
            }),
        ),
      ) as Promise<{ time: number; value: number }[]>;
    const before = await stored();
    expect(before.length).toBeGreaterThan(2);
    expect(before.length).toBeLessThan(40);
    // The point farthest from its neighbours, where the line is flattest.
    const gap = (i: number) => Math.min(before[i]!.time - before[i - 1]!.time, before[i + 1]!.time - before[i]!.time);
    const chosen = before.slice(1, -1).reduce((best, _, i) => (gap(i + 1) > gap(best) ? i + 1 : best), 1);
    const box = (await page.locator(".pitch-track").boundingBox())!;
    // Its height in the picture is where its column is blue.
    const at = await page.locator(".pitch-track canvas").evaluate((c: HTMLCanvasElement, t: number) => {
      const root = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.75;
      const [left, right] = [Math.round(root * 5.4), Math.round(root * 4)];
      const x = Math.round(left + t * (c.clientWidth - left - right));
      const { data } = c.getContext("2d")!.getImageData(x, 30, 1, c.height - 30);
      const ys = [];
      for (let y = 0; y < data.length / 4; y++) if (data[y * 4 + 2]! - data[y * 4]! > 100) ys.push(y + 30);
      return { x, y: (ys[0]! + ys.at(-1)!) / 2 };
    }, before[chosen]!.time / 4.1512);
    await page.mouse.move(box.x + at.x, box.y + at.y);
    await page.mouse.down();
    await page.mouse.move(box.x + at.x, box.y + at.y - 30, { steps: 5 });
    await page.mouse.up();
    const after = await stored();
    expect(after[chosen]!.value).toBeGreaterThan(before[chosen]!.value + 3);
    expect(after.filter((p, i) => p.value !== before[i]!.value).length).toBe(1);
    await page.keyboard.press("Control+z");
    expect(await stored()).toEqual(before);
  }, 30_000);
});

describe("files", () => {
  test("a TextGrid opens on the recording, and Batch measures its labelled intervals", async () => {
    const { page } = await opened("voice_low.wav");
    await drag(page, 0.2, 0.4);
    await page.keyboard.press("Enter");
    await page.keyboard.type("a, \"quoted\"");
    await page.keyboard.press("Enter");
    const grid = await exportItem(page, /^TextGrid Ctrl/);
    const path = `${import.meta.dir}/voice_low.TextGrid`;
    await Bun.write(path, grid.bytes);
    try {
      const other = await opened("voice_low.wav");
      await openFiles(other.page, path);
      await other.page.waitForSelector(".tier");
      expect(text((await exportItem(other.page, "TextGrid")).bytes)).toBe(text(grid.bytes));

      await other.page.getByRole("button", { name: "Batch" }).click();
      await openFiles(other.page, "voice_low.wav", "voice_high.wav", path);
      await other.page.waitForFunction(() => document.querySelectorAll("tbody tr").length === 2 && !document.querySelector(".waiting"));
      await other.page.getByLabel("Part").selectOption({ label: "Tier Tier 1" });
      await other.page.waitForFunction(() => !document.querySelector(".waiting") && document.querySelector("tbody .problem"));
      const rows = await other.page.locator("tbody tr").allInnerTexts();
      expect(rows[0]).toContain('a, "quoted"');
      expect(rows[1]).toContain("No TextGrid with the same name");
      const csv = await download(other.page, () => other.page.getByRole("button", { name: "Export CSV" }).click());
      expect(text(csv.bytes)).toContain('voice_low.wav,Tier 1,"a, ""quoted""",');
    } finally {
      await Bun.file(path).delete();
    }
  }, 40_000);

  test("compressed formats open", async () => {
    const formats = `${AUDIO}/../formats`;
    const { page, problems } = await opened("voice_low.wav");
    for (const name of ["speech.mp3", "speech.ogg", "speech.m4a", "s16.flac", "s24be.aiff"]) {
      await openFiles(page, `${formats}/${name}`);
      await page.waitForFunction((n) => document.querySelector(".file-name")?.textContent?.includes(n), name);
      await settled(page);
      // The FLAC and AIFF files last a few milliseconds, which is too short for the standard pitch floor.
      const alerts = (await page.locator("[role=alert]").allInnerTexts()).filter((t) => !t.startsWith("The recording is too short"));
      expect([name, alerts]).toEqual([name, []]);
    }
    expect(problems).toEqual([]);
  }, 40_000);

  test("a file that is not a recording gives a message and leaves the open one", async () => {
    const { page } = await opened("voice_low.wav");
    const path = `${import.meta.dir}/not-audio.wav`;
    await Bun.write(path, "hello");
    await openFiles(page, path);
    await page.waitForSelector(".message[role=alert]");
    await Bun.file(path).delete();
    expect(await page.locator(".file-name").innerText()).toBe("voice_low.wav");
  }, 30_000);

  test("a recording can be renamed", async () => {
    const { page } = await opened("voice_low.wav");
    await page.getByRole("button", { name: "voice_low.wav" }).click();
    await page.getByRole("menuitem", { name: "Rename" }).click();
    await page.getByLabel("Name", { exact: true }).waitFor();
    await page.keyboard.type("patient 7");
    await page.keyboard.press("Enter");
    expect(await page.locator(".file-name").innerText()).toBe("patient 7.wav");
    await page.waitForTimeout(500);
    await page.reload();
    await settled(page);
    expect((await exportItem(page, "Measurements")).name).toBe("patient 7 measurements.csv");
  }, 30_000);
});

/** 16-bit mono WAV. */
function wavFile(samples: Float32Array, sampleRate: number): Uint8Array {
  const out = new DataView(new ArrayBuffer(44 + samples.length * 2));
  const word = (at: number, s: string) => [...s].forEach((c, i) => out.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  out.setUint32(4, 36 + samples.length * 2, true);
  word(8, "WAVEfmt ");
  out.setUint32(16, 16, true);
  out.setUint16(20, 1, true);
  out.setUint16(22, 1, true);
  out.setUint32(24, sampleRate, true);
  out.setUint32(28, sampleRate * 2, true);
  out.setUint16(32, 2, true);
  out.setUint16(34, 16, true);
  word(36, "data");
  out.setUint32(40, samples.length * 2, true);
  samples.forEach((x, i) => out.setInt16(44 + i * 2, Math.round(x * 32767), true));
  return new Uint8Array(out.buffer);
}

describe("microphone", () => {
  const microphone = (file: string) =>
    launch(["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", `--use-file-for-fake-audio-capture=${file}`]);

  test.each(["track", "worklet"])("shows the last seconds, opens the recording, and keeps it (%s)", async (way) => {
    const own = await microphone(`${AUDIO}/voice_low.wav`);
    try {
      const { page, problems } = await open(own, site.app, { permissions: ["microphone"] });
      // Browsers without this use an audio worklet.
      if (way === "worklet") await page.evaluate(() => delete (window as any).MediaStreamTrackProcessor);
      await page.getByRole("button", { name: "Record", exact: true }).click();
      await page.waitForFunction(() => /0:0[3-9]/.test(document.querySelector(".microphone .time")?.textContent ?? ""), undefined, { timeout: 9000 });
      // The engine's spectrogram of the last seconds is there: many different shades.
      const shades = await page.locator(".live-analysis canvas").evaluate((c: HTMLCanvasElement) => {
        const { data } = c.getContext("2d")!.getImageData(c.width * 0.6, 20, c.width * 0.2, c.height - 40);
        return new Set(data.filter((_, i) => i % 4 === 0)).size;
      });
      expect(shades).toBeGreaterThan(100);
      expect(await page.locator(".microphone .problem").count()).toBe(0);
      await page.keyboard.press("Space");
      await settled(page);
      expect(Number(await field(page, "Duration").inputValue())).toBeGreaterThan(2.9);
      // voice_low.wav glides from 95 to 140 Hz.
      expect(Number(await value(page, "Median"))).toBeGreaterThan(95);
      expect(Number(await value(page, "Median"))).toBeLessThan(140);
      expect(problems).toEqual([]);
      await page.waitForTimeout(500);
      await page.reload();
      await settled(page);
      expect(await page.locator(".file-name").innerText()).toStartWith("recording ");
    } finally {
      await own.close();
    }
  }, 40_000);

  test("loses no sample while analyses run and the page is blocked", async () => {
    // Longer than the recording: the fake microphone jumps when it starts the file again.
    const rate = 44100;
    const w = (2 * Math.PI * 440) / rate;
    const file = `${import.meta.dir}/sine.wav`;
    await Bun.write(file, wavFile(Float32Array.from({ length: 20 * rate }, (_, i) => 0.5 * Math.sin(w * i)), rate));
    const own = await microphone(file);
    try {
      const { page } = await open(own, site.app, { permissions: ["microphone"] });
      // A long recording whose measurements are still being computed.
      const speech = new Uint8Array(await Bun.file(`${AUDIO}/sentence_male.wav`).arrayBuffer(), 44);
      const all = new Float32Array(44100 * 60);
      const view = new DataView(speech.buffer, 44);
      for (let i = 0; i < all.length; i++) all[i] = view.getInt16((i % (speech.length >> 1)) * 2, true) / 32768;
      const long = `${import.meta.dir}/long.wav`;
      await Bun.write(long, wavFile(all, 44100));
      await openFiles(page, long);
      await Bun.file(long).delete();
      await page.waitForSelector(".wave");
      await page.getByRole("button", { name: "Record", exact: true }).click();
      await page.waitForFunction(() => /0:0[1-9]/.test(document.querySelector(".microphone .time")?.textContent ?? ""));
      for (let i = 0; i < 8; i++) {
        await page.evaluate(() => {
          const until = performance.now() + 400;
          while (performance.now() < until);
        });
      }
      await page.keyboard.press("Space");
      await page.waitForFunction(() => document.querySelector(".file-name")?.textContent?.startsWith("recording "), undefined, { timeout: 15_000 });
      const bytes = (await exportItem(page, "Sound")).bytes;
      const data = new DataView(bytes.buffer, bytes.byteOffset + 44);
      const x = Float64Array.from({ length: (bytes.length - 44) >> 1 }, (_, i) => data.getInt16(i * 2, true) / 32768);
      const recorded = new DataView(bytes.buffer, bytes.byteOffset).getUint32(24, true);
      expect(x.length / recorded).toBeGreaterThan(3.5);
      // A sine fulfils x[n+1] + x[n-1] = 2 cos(w) x[n]. A lost or repeated sample breaks that.
      const c = 2 * Math.cos((2 * Math.PI * 440) / recorded);
      let breaks = 0;
      let sounding = 0;
      // The first 10 ms can be cut anywhere.
      for (let i = recorded / 100; i < x.length - 1; i++) {
        if (Math.abs(x[i + 1]! + x[i - 1]! - c * x[i]!) > 2e-3) breaks++;
        if (Math.abs(x[i]!) > 0.25) sounding++;
      }
      expect(sounding / x.length).toBeGreaterThan(0.5);
      expect(breaks).toBe(0);
    } finally {
      await own.close();
      await Bun.file(file).delete();
    }
  }, 60_000);

  test("says so when the microphone is refused", async () => {
    const own = await launch(["--use-fake-device-for-media-stream", "--deny-permission-prompts"]);
    try {
      const { page } = await open(own, site.app);
      await page.getByRole("button", { name: "Record", exact: true }).click();
      await page.waitForSelector(".message[role=alert]");
      expect(await page.locator(".message").innerText()).toContain("did not allow access to the microphone");
      expect(await page.locator(".empty").count()).toBe(1);
    } finally {
      await own.close();
    }
  }, 30_000);
});

describe("a recording that crashes the page", () => {
  const spoil = (page: Page) =>
    page.evaluate(
      () =>
        new Promise<void>((done) => {
          const r = indexedDB.open("parla");
          r.onsuccess = () => {
            const work = r.result.transaction("work", "readwrite").objectStore("work");
            const all = work.getAll();
            all.onsuccess = () => {
              const entry = all.result[0];
              entry.doc.tiers = [null];
              work.put(entry).onsuccess = () => done();
            };
          };
        }),
    );

  test("is offered at the next visit, not opened, and can be removed", async () => {
    const { page } = await opened("voice_low.wav");
    await page.waitForTimeout(700);
    await spoil(page);
    await page.reload();
    await page.getByText("The page failed").waitFor();
    for (let visit = 0; visit < 2; visit++) {
      await page.reload();
      await page.getByText("The page failed with voice_low.wav.").waitFor();
      expect(await page.getByRole("button", { name: "Open a file", exact: true }).isVisible()).toBe(true);
    }
    await page.getByRole("button", { name: "Remove it" }).click();
    await page.waitForFunction(() => !document.body.innerText.includes("voice_low.wav"));
    await openFiles(page, "voice_high.wav");
    await settled(page);
    await page.waitForTimeout(700);
    await page.reload();
    await settled(page);
    expect(await page.locator(".file-name").innerText()).toBe("voice_high.wav");
  }, 40_000);

  test("can be tried again; leaving while a recording opens is no crash", async () => {
    const { page } = await opened("voice_low.wav");
    await page.waitForTimeout(700);
    await page.evaluate(async () => {
      const [work] = await new Promise<any[]>((done) => {
        const r = indexedDB.open("parla");
        r.onsuccess = () => {
          const all = r.result.transaction("work").objectStore("work").getAll();
          all.onsuccess = () => done(all.result);
        };
      });
      localStorage.setItem("parla-opening", work.key);
    });
    await page.reload();
    await page.getByRole("button", { name: "Open the last recording again" }).click();
    await settled(page);
    await page.reload();
    await page.waitForTimeout(50);
    await page.reload();
    await settled(page);
    expect(await page.locator(".file-name").innerText()).toBe("voice_low.wav");
  }, 40_000);
});

describe("speaker", () => {
  test("a low voice is asked about once, and only while nobody chose", async () => {
    const { page } = await opened("voice_low.wav");
    const question = page.getByRole("button", { name: "Low voice. Ceiling for men, 5000 Hz?" });
    await question.click();
    expect(await page.getByLabel("Speaker").evaluate((s: HTMLSelectElement) => s.selectedOptions[0]!.text)).toBe("Adult male, 5000 Hz");
    expect(await question.count()).toBe(0);
    await page.getByLabel("Speaker").selectOption("female");
    await settled(page);
    expect(await question.count()).toBe(0);
    const other = await opened("voice_low.wav");
    await other.page.getByRole("button", { name: "Keep 5500 Hz" }).click();
    expect(await other.page.getByRole("button", { name: /^Low voice/ }).count()).toBe(0);
    const high = await opened("voice_high.wav");
    expect(await high.page.getByRole("button", { name: /^Low voice/ }).count()).toBe(0);
  }, 40_000);
});

describe("vowels", () => {
  const rows = (page: Page) => page.locator(".vowel-table tbody tr:not(.token)");
  const counts = async (page: Page) => (await rows(page).locator("td:nth-child(2)").allInnerTexts()).map(Number);
  const line = (page: Page) => page.locator("#vowel-line").innerText();
  const plane = async (page: Page) => (await page.locator(".vowel-plane").boundingBox())!;

  test("with nothing open, the sample is there and named: see its vowels, play one, open it in Analyze", async () => {
    const { page, problems } = await open(browser, site.app);
    await page.getByRole("button", { name: "Vowels", exact: true }).click();
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
    expect(await page.getByLabel("Vowels of").evaluate((s: HTMLSelectElement) => s.selectedOptions[0]!.text)).toStartWith("Sample: ");
    expect((await counts(page)).reduce((a, b) => a + b, 0)).toBe(54);
    expect(await page.getByLabel("Published").inputValue()).toBe("hillenbrand-1995/women");
    await page.getByRole("button", { name: "iy", exact: true }).click();
    const tokens = page.locator(".vowel-table .token button");
    expect(await tokens.count()).toBe(8);
    await tokens.nth(1).click();
    await page.getByRole("button", { name: "Stop" }).waitFor();
    expect(await line(page)).toMatch(/^iy, clb_hate\.wav, 0\.73–0\.96 s, 230 ms: F1 \d+, F2 \d+ Hz$/);
    await page.getByRole("button", { name: "Open in Analyze" }).click();
    await settled(page);
    expect(await field(page, "Start").inputValue()).toBe("0.7320");
    expect(await page.locator("#position").innerText()).toContain("label iy");
    // The same vowels are there on coming back, not only those of the opened file.
    await page.getByRole("button", { name: "Vowels", exact: true }).click();
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr:not(.token)").length === 14);
    expect(problems).toEqual([]);
  }, 40_000);

  test("press to hear a vowel, draw to hear a glide with the timing of the hand, and keep it", async () => {
    const { page, problems } = await open(browser, `${site.app}#sample=batch&vowels`);
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
    const box = await plane(page);
    // Between the clouds.
    const [x, y] = [box.x + box.width * 0.45, box.y + box.height * 0.62];
    await page.mouse.click(x, y);
    await page.getByRole("button", { name: "Stop" }).waitFor();
    await page.getByRole("button", { name: "Play vowel" }).waitFor();
    await page.mouse.move(x, y);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) {
      await page.mouse.move(x - i * 20, y - i * 15);
      await page.waitForTimeout(40);
    }
    await page.mouse.up();
    await page.getByRole("button", { name: "Play glide" }).waitFor();
    const seconds = Number(await page.getByLabel("Duration", { exact: true }).inputValue());
    expect(seconds).toBeGreaterThan(0.3);
    expect(seconds).toBeLessThan(1.5);
    await page.mouse.move(2, 2);
    const glide = await line(page);
    await page.getByRole("button", { name: "Reverse" }).click();
    await page.waitForFunction((g) => document.querySelector("#vowel-line")!.textContent !== g, glide);
    const [a, b] = glide.replace("Glide from ", "").split(" to ");
    expect(await line(page)).toBe(`Glide from ${b} to ${a}`);
    const wav = await download(page, () => page.getByRole("button", { name: "Save WAV" }).click());
    expect(wav.name).toBe("glide.wav");
    expect(new DataView(wav.bytes.buffer).getUint32(40, true) / 2 / 44100).toBeCloseTo(seconds, 1);
    await page.getByRole("button", { name: "Analyze the synthetic vowel" }).click();
    await settled(page);
    expect(await page.locator(".file-name").innerText()).toBe("glide.wav");
    expect(problems).toEqual([]);
  }, 40_000);

  test("a person's own labels: vowels are found among phones, and no published ones are assumed", async () => {
    const { page } = await open(browser, `${site.app}#sample=woman`);
    await settled(page);
    await page.getByRole("button", { name: "Vowels", exact: true }).click();
    await rows(page).first().waitFor();
    expect(await page.getByLabel("Tier").inputValue()).toBe("phones");
    expect(await page.getByLabel("Published").inputValue()).toBe("none");
    expect(await page.locator(".vowel-table").first().locator("tbody button").allInnerTexts()).toEqual(["aa", "ah", "ao", "ax", "er", "ey", "ih", "ow"]);
    // Another label can be added, and a vowel left out.
    await page.locator("summary", { hasText: "Other labels" }).click();
    await page.getByLabel("Show w", { exact: true }).check();
    await page.getByLabel("Show aa", { exact: true }).uncheck();
    const csv = text((await exportItem(page, "Vowels (CSV)")).bytes);
    expect(csv).toContain("sentence_woman.wav,w,w,");
    expect(csv).not.toContain(",aa,aa,");
    await page.locator(".panel .settings .more").click();
    await page.getByLabel("Shortest vowel").fill("60");
    await page.getByLabel("Shortest vowel").press("Enter");
    await page.getByText(/^\d+ shorter than 60 ms left out\.$/).waitFor();
  }, 40_000);

  test("without labels: the selection is a cross among the published vowels, and other people's vowels are not loaded", async () => {
    const { page } = await opened("voice_low.wav");
    await drag(page, 0.2, 0.4);
    await page.getByRole("button", { name: "Vowels", exact: true }).click();
    await page.getByText("This recording has no labelled vowels").waitFor();
    expect(await rows(page).count()).toBe(0);
    expect(await page.getByLabel("Published").inputValue()).toBe("hillenbrand-1995/women");
    // By keyboard: to the cross and beyond, and hear what is there.
    await page.locator(".vowel-plane").focus();
    for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowLeft");
    const here = await line(page);
    expect(here).toMatch(/^F1 \d+, F2 \d+ Hz\./);
    await page.keyboard.press("Space");
    await page.getByRole("button", { name: "Stop" }).waitFor();
    await page.getByRole("button", { name: "vowels of the sample" }).click();
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
  }, 40_000);

  test("means and ellipses follow the scale; the means are those of the exported vowels", async () => {
    const { page } = await open(browser, `${site.app}#sample=batch&vowels`);
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
    const table = async (item: string) => text((await exportItem(page, item)).bytes).replace("\uFEFF", "").trim().split("\r\n").map((l) => l.split(","));
    const tokens = (await table("Vowels (CSV)")).slice(1);
    const [head, ...means] = await table("Means (CSV)");
    expect(head).toEqual(["vowel", "count", "f1_hz", "f2_hz", "f1_sd_hertz", "f2_sd_hertz"]);
    for (const [vowel, count, f1] of means) {
      const own = tokens.filter((t) => t[2] === vowel).map((t) => Number(t[6]));
      expect(own.length).toBe(Number(count));
      expect(Number(f1)).toBeCloseTo(own.reduce((a, b) => a + b, 0) / own.length, 6);
    }
    await page.getByLabel("Scale").selectOption("bark");
    await page.waitForTimeout(300);
    const bark = (await table("Means (CSV)")).slice(1);
    expect(bark.length).toBe(means.length);
    expect(Number(bark[0]![3])).not.toBe(Number(means[0]![3]));
    expect(Math.abs(Number(bark[0]![3]) - Number(means[0]![3]))).toBeLessThan(40);
  }, 40_000);
});

describe("what the panel and the bar say", () => {
  test("voiceless parts are pointed out where formants are measured, vowels are not", async () => {
    const { page } = await open(browser, `${site.app}#sample=woman`);
    await settled(page);
    const hint = page.getByText("select a vowel for its formants");
    expect(await hint.innerText()).toStartWith("Partly voiceless");
    const phones = (await page.locator(".tier-body").nth(1).boundingBox())!;
    const pick = async (at: number) => {
      await page.mouse.click(phones.x + phones.width * at, phones.y + phones.height / 2);
      await settled(page);
    };
    // "ao", then "sh", of "shore".
    await pick(0.61);
    expect(await hint.count()).toBe(0);
    await pick(0.54);
    expect(await hint.innerText()).toStartWith("Mostly voiceless");
    // The numbers are not touched by it, and the median comes first.
    expect(await page.locator(".values.columns thead").innerText()).toMatch(/Median\s+Mean\s+SD/);
  }, 40_000);

  test("Play says what it plays, and nothing beside it moves", async () => {
    const { page } = await opened("voice_low.wav");
    const zoom = page.getByRole("button", { name: "Zoom out" });
    const place = async () => (await zoom.boundingBox())!.x;
    const at = await place();
    await page.getByRole("button", { name: "Play", exact: true }).waitFor();
    await drag(page, 0.3, 0.5);
    await page.getByRole("button", { name: "Play selection" }).waitFor();
    expect(await place()).toBe(at);
    await drag(page, 0.6, 0.6);
    await page.getByRole("button", { name: "Play from cursor" }).click();
    await page.getByRole("button", { name: "Stop" }).waitFor();
    expect(await place()).toBe(at);
  }, 30_000);

  test("the measures of voice quality are in view on a small laptop, also with a question about the voice", async () => {
    for (const file of ["voice_low.wav", "voice_high.wav"]) {
      const { page } = await open(browser, site.app, { viewport: { width: 1280, height: 720 } });
      await openFiles(page, file);
      await settled(page);
      await drag(page, 0.2, 0.4);
      await settled(page);
      const settings = (await page.locator(".settings").boundingBox())!;
      for (const label of ["HNR, voiced parts", "Jitter (local)", "Shimmer (local)", "CPPS"]) {
        const row = (await page.getByRole("rowheader", { name: label, exact: true }).boundingBox())!;
        expect([label, row.y + row.height <= settings.y]).toEqual([label, true]);
      }
    }
  }, 40_000);

  test("Parla leads to the start page, but not out of a recording", async () => {
    const { page } = await opened("voice_low.wav");
    await page.getByRole("link", { name: "Parla", exact: true }).click();
    await page.getByRole("heading", { name: "Compared with Praat" }).waitFor();
    const own = await launch(["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"]);
    try {
      const recording = await open(own, site.app, { permissions: ["microphone"] });
      await recording.page.getByRole("button", { name: "Record", exact: true }).click();
      await recording.page.locator(".microphone").waitFor();
      expect(await recording.page.getByRole("link", { name: "Parla", exact: true }).count()).toBe(0);
    } finally {
      await own.close();
    }
  }, 40_000);
});

describe("samples", () => {
  test("the example opens with its labels, speaker and source; a link opens a sample", async () => {
    const { page, problems } = await open(browser, site.app);
    await page.getByRole("button", { name: /^Sentence, woman/ }).click();
    await settled(page);
    expect(await page.locator(".file-name").innerText()).toBe("sentence_woman.wav");
    expect(await page.locator(".tier").count()).toBe(2);
    expect(await page.locator(".file .note").innerText()).toBe("Natural speech, CMU ARCTIC licence");
    expect(page.url()).toEndWith("#sample=woman");
    expect(await page.getByRole("button", { name: "Undo" }).isDisabled()).toBe(true);

    await page.goto(`${site.app}#sample=creaky`);
    await page.waitForFunction(() => document.querySelector(".file-name")?.textContent === "creaky.wav");
    await settled(page);
    await openSettings(page);
    for (const group of ["Pitch", "Voice quality"]) {
      const box = page.locator(".settings details", { has: page.locator("summary", { hasText: group }) });
      await box.locator("summary").click();
      expect(await box.getByLabel("Pitch floor").inputValue()).toBe("40");
    }
    await page.reload();
    await settled(page);
    expect(await page.locator(".file-name").innerText()).toBe("creaky.wav");
    await openFiles(page, "voice_low.wav");
    await page.waitForFunction(() => document.querySelector(".file-name")?.textContent === "voice_low.wav");
    expect(page.url()).not.toContain("#");
    expect(problems).toEqual([]);
  }, 40_000);

  test("the set for Batch is measured by vowel", async () => {
    const { page } = await open(browser, `${site.app}#sample=batch`);
    await page.waitForFunction(() => document.querySelectorAll("tbody tr.first").length === 8 && !document.querySelector(".waiting"), undefined, { timeout: 25_000 });
    expect(await page.getByLabel("Part").evaluate((s: HTMLSelectElement) => s.selectedOptions[0]!.text)).toBe("Tier vowels");
    expect(await page.locator("tbody tr").count()).toBeGreaterThan(20);
    expect(await page.locator("tbody .problem").count()).toBe(0);
  }, 40_000);
});

test("a recording that is open in two tabs says so", async () => {
  const { page } = await opened("voice_low.wav");
  await page.waitForTimeout(600);
  const second = await page.context().newPage();
  await second.goto(site.app);
  await second.getByText("also open in another tab").waitFor({ timeout: 5000 });
  expect(await page.getByText("also open in another tab").count()).toBe(0);
  await page.close();
  await second.reload();
  await settled(second);
  // Opening it again in the same tab is no second tab.
  await openFiles(second, "voice_low.wav");
  await second.waitForTimeout(500);
  expect(await second.getByText("also open in another tab").count()).toBe(0);
}, 30_000);

test("the page cannot send anything to another server", async () => {
  const { page } = await open(browser, site.app);
  const send = () => fetch("https://example.org/", { method: "POST", body: "x" }).then(() => "sent", () => "refused");
  const refused = page.waitForEvent("console", { predicate: (m) => m.text().includes("Content Security Policy"), timeout: 5000 });
  expect(await page.evaluate(send)).toBe("refused");
  await refused;
}, 20_000);

describe("offline", () => {
  const ready = (page: Page) => page.evaluate(() => navigator.serviceWorker.ready.then(() => {}));

  test("everything works without a connection after the first visit", async () => {
    const own = serve();
    const { page } = await open(browser, own.app);
    await ready(page);
    own.stop();
    await page.reload();
    expect(await page.locator('link[rel="icon"]').getAttribute("href")).toStartWith("data:image/svg+xml");
    await page.getByRole("button", { name: /^Sentence, woman/ }).click();
    await settled(page);
    expect(await page.locator(".tier").count()).toBe(2);
    await page.goto(`${own.app}#sample=man`);
    await page.waitForFunction(() => document.querySelector(".file-name")?.textContent === "sentence_man.wav");
  }, 40_000);

  test("Trials, visited alone, opens without a connection too", async () => {
    const own = serve();
    const { page } = await open(browser, `${own.url}trials.html`);
    await ready(page);
    own.stop();
    await page.reload();
    await page.getByRole("button", { name: "Open folder" }).waitFor({ timeout: 5000 });
    await page.goto(own.app);
    await page.getByRole("button", { name: "Record" }).waitFor({ timeout: 5000 });
  }, 40_000);

  test("a file that is not of the new version is not kept as if it were", async () => {
    const folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
    await cp(DIST, folder, { recursive: true });
    const about = join(folder, "about.html");
    await Bun.write(about, `${await Bun.file(about).text()}<!-- old -->`);
    const own = serve(folder);
    try {
      const { page } = await open(browser, own.app);
      const state = await page.evaluate(async () => {
        const worker = (await navigator.serviceWorker.register("./service-worker.js")).installing!;
        while (worker.state === "installing") await new Promise((f) => setTimeout(f, 50));
        return worker.state;
      });
      expect(state).toBe("redundant");
    } finally {
      own.stop();
      await rm(folder, { recursive: true });
    }
  }, 40_000);

  test("a new version is there at the next visit, and in a page that somebody comes back to", async () => {
    const folder = await mkdtemp(join(process.env.TMPDIR ?? "/tmp", "parla-"));
    await cp(DIST, folder, { recursive: true });
    const own = serve(folder);
    try {
      const { page } = await open(browser, own.app);
      await ready(page);
      expect(await page.title()).toBe("Parla");
      const index = join(folder, "app.html");
      const publish = async (from: string, to: string) => {
        // As a build does: another title, and the script has another name.
        const html = await Bun.file(index).text();
        const script = /src="\.\/(chunk-[^"]+\.js)"/.exec(html)![1]!;
        const renamed = `chunk-${to.replace(" ", "")}.js`;
        await cp(join(folder, script), join(folder, renamed));
        await rm(join(folder, script));
        await Bun.write(index, html.replace(`<title>${from}`, `<title>${to}`).replaceAll(script, renamed));
        await writeServiceWorker(folder);
      };
      await publish("Parla", "Parla 2");
      await page.reload();
      expect(await page.title()).toBe("Parla 2");
      await ready(page);
      // Nothing is open: the page changes by itself.
      await publish("Parla 2", "Parla 3");
      const back = () => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));
      await page.waitForTimeout(1500);
      await back();
      await page.waitForFunction(() => document.title === "Parla 3", undefined, { timeout: 10_000 });
      // With a recording it only says so.
      await page.getByRole("button", { name: /^Sentence, woman/ }).click();
      await settled(page);
      await publish("Parla 3", "Parla 4");
      await page.waitForTimeout(1500);
      await back();
      await page.getByText("A new version of Parla is there.").waitFor({ timeout: 10_000 });
      expect(await page.title()).toBe("Parla 3");
      await page.reload();
      expect(await page.title()).toBe("Parla 4");
      await settled(page);
      // The start page is the newest one too.
      await Bun.write(join(folder, "index.html"), "<title>Start 2</title>");
      await page.goto(own.url);
      expect(await page.title()).toBe("Start 2");
      own.stop();
      await page.goto(own.app);
      expect(await page.title()).toBe("Parla 4");
    } finally {
      own.stop();
      await rm(folder, { recursive: true });
    }
  }, 40_000);
});

describe("batch", () => {
  test("measures files and labelled intervals, and keeps failures with the reason", async () => {
    const { page } = await open(browser, site.app);
    await page.getByRole("button", { name: "Batch" }).click();
    const bad = `${import.meta.dir}/batch.test.txt`;
    await Bun.write(bad, "not a sound");
    await openFiles(page, "voice_low.wav", "voice_high.wav", "short.wav", bad);
    await Bun.file(bad).delete();
    await page.waitForFunction(() => document.querySelectorAll("tbody tr").length === 4 && !document.querySelector(".waiting"), undefined, { timeout: 20_000 });
    expect(await page.locator("tbody tr").last().innerText()).toContain("batch.test.txt");
    expect((await page.locator("tbody tr").last().locator("td.problem").innerText()).length).toBeGreaterThan(10);
    const csv = await download(page, () => page.getByRole("button", { name: "Export CSV" }).click());
    expect(text(csv.bytes).trim().split("\r\n").length).toBe(5);
  }, 40_000);
});

describe("small screens", () => {
  const phone = { viewport: { width: 320, height: 690 }, hasTouch: true, isMobile: true, text: 200 };
  test("two fingers zoom around the point between them, one finger selects", async () => {
    const { page } = await open(browser, site.app, { ...phone, text: undefined });
    await openFiles(page, "sentence_male.wav");
    await settled(page);
    const visible = async () => (await page.locator(".overview").getAttribute("aria-valuetext"))!.match(/[\d.]+/g)!.map(Number);
    const box = (await page.locator("#tracks").boundingBox())!;
    const touch = await page.context().newCDPSession(page);
    const at = (...xs: number[]) => xs.map((x, id) => ({ x: box.x + box.width * x, y: box.y + 60, id }));
    const send = (type: "touchStart" | "touchMove" | "touchEnd", ...xs: number[]) => touch.send("Input.dispatchTouchEvent", { type, touchPoints: at(...xs) });
    await send("touchStart", 0.4);
    await send("touchStart", 0.4, 0.6);
    for (const d of [0.05, 0.1, 0.15, 0.2]) await send("touchMove", 0.4 - d, 0.6 + d);
    await send("touchEnd");
    const [from, to, all] = (await visible()) as [number, number, number];
    expect(to - from).toBeCloseTo(all / 3, 1);
    expect((from + to) / 2).toBeCloseTo(all / 2, 1);
    expect(await page.locator(".measurements h2").innerText()).toBe("Whole recording");
    await send("touchStart", 0.2);
    for (const x of [0.3, 0.4, 0.5]) await send("touchMove", x);
    await send("touchEnd");
    expect(await page.locator(".measurements h2").innerText()).toBe("Selection");
    expect(Number(await field(page, "Duration").inputValue())).toBeCloseTo((all / 3) * 0.3, 1);
  }, 30_000);

  // Other computers have wider fonts.
  test.each(["", "DejaVu Sans, Verdana"])("nothing is wider than the screen and every bar fits %s", async (font) => {
    const { page } = await open(browser, site.app, phone);
    await page.evaluate((f) => { document.body.style.fontFamily = f; }, font);
    const wide = () =>
      page.evaluate(() =>
        [...document.querySelectorAll("button, input, select, h2, h3, th, td, label, .file-name")]
          .filter((e) => !e.closest(".table-scroll, .sideways, .hidden"))
          .map((e) => ({ name: e.textContent || e.getAttribute("aria-label"), right: e.getBoundingClientRect().right, left: e.getBoundingClientRect().left }))
          .filter((r) => r.right > innerWidth + 0.5 || r.left < -0.5),
      );
    expect(await wide()).toEqual([]);
    await openFiles(page, "sentence_male.wav");
    await settled(page);
    expect(await wide()).toEqual([]);
    // No word of the menu is broken: every layer takes one line.
    await page.getByRole("button", { name: "Menu" }).tap();
    const heights = await page.locator('[role="menuitemcheckbox"] .text').evaluateAll((all) => all.map((e) => e.getBoundingClientRect().height));
    expect(new Set(heights).size).toBe(1);
    await page.keyboard.press("Escape");
    // The next recording is one tap away.
    expect(await page.getByRole("button", { name: "Record", exact: true }).isVisible()).toBe(true);
    // With the most fields that Settings and Spectrum can show.
    await openSettings(page);
    await page.locator(".settings summary", { hasText: "Formants" }).tap();
    await page.getByLabel("Tracks").selectOption("5");
    await page.locator(".settings summary", { hasText: "Spectrogram" }).tap();
    await page.locator(".measurements summary", { hasText: "Spectrum" }).tap();
    for (const type of ["average", "prediction"]) {
      await page.getByLabel("Type", { exact: true }).selectOption(type);
      await page.waitForTimeout(500);
      expect(await wide()).toEqual([]);
    }
    // Everything about formants, for a selection.
    await page.getByLabel("Tracks").selectOption("0");
    for (const [label, v] of [["End", "1.4"], ["Start", "1.2"]] as const) {
      await page.getByLabel(label, { exact: true }).fill(v);
      await page.getByLabel(label, { exact: true }).press("Enter");
    }
    await page.getByRole("button", { name: "More formant values" }).tap();
    await page.getByRole("button", { name: "Ceiling for this selection" }).tap();
    await page.locator(".ceilings label").first().tap();
    await page.locator(".tract").waitFor();
    await page.locator(".settings details", { has: page.locator("summary", { hasText: "Formants" }) }).getByLabel("Method", { exact: true }).selectOption("robust");
    await page.waitForTimeout(500);
    expect(await wide()).toEqual([]);
    await page.locator(".content").evaluate((e) => e.scrollTo(0, 0));
    await page.locator("#tracks").tap();
    await page.getByRole("button", { name: "Add tier" }).tap();
    await page.getByRole("menuitem", { name: "Interval tier" }).tap();
    expect(await wide()).toEqual([]);
    await page.getByLabel("Mode").selectOption("vowels");
    await page.waitForTimeout(500);
    expect(await wide()).toEqual([]);
    await page.getByLabel("Vowels of").selectOption("sample");
    await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
    await page.getByRole("button", { name: "iy", exact: true }).tap();
    await page.locator(".token button").first().tap();
    for (const group of ["Synthetic vowel", "Published vowels"]) await page.locator(".settings summary", { hasText: group }).tap();
    expect(await wide()).toEqual([]);
    await page.getByLabel("Mode").selectOption("edit");
    await page.waitForTimeout(500);
    expect(await wide()).toEqual([]);
    await page.getByLabel("Edit", { exact: true }).selectOption("formants");
    await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
    await page.getByRole("button", { name: "Scale all" }).tap();
    await page.getByRole("button", { name: "Play result" }).tap();
    await page.waitForFunction(() => document.querySelector(".measured")?.textContent !== "");
    expect(await wide()).toEqual([]);
    await page.getByLabel("Mode").selectOption("batch");
    expect(await wide()).toEqual([]);
  }, 40_000);
});
