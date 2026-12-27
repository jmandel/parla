// The numbers that the app exports, against Praat running the script that the app exports.
// Needs PRAAT (a Praat 7 executable) and a build of the app.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { copyFile, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { zipFolder } from "../src/files/zip";
import { AUDIO, launch, open, openFiles, openSettings, serve, settled } from "./harness";

const { PRAAT, TMPDIR = "/tmp" } = process.env;
let browser: Browser;
let site: ReturnType<typeof serve>;
let folder: string;
beforeAll(async () => {
  site = serve();
  browser = await launch();
  folder = await mkdtemp(join(TMPDIR, "parla-"));
}, 30_000);
afterAll(async () => {
  await browser?.close();
  site?.stop();
  if (folder) await rm(folder, { recursive: true });
});

async function exported(page: Page, name: string): Promise<string> {
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Export" }).click();
  await page.getByRole("menuitem", { name }).click();
  return Bun.file((await (await waiting).path())!).text();
}

/** What Praat calls each column. */
const NAMES: Record<string, string> = {
  pitch_mean_hz: "Mean pitch (Hz)",
  pitch_median_hz: "Median pitch (Hz)",
  pitch_sd_hz: "Standard deviation of pitch (Hz)",
  pitch_min_hz: "Minimum pitch (Hz)",
  pitch_max_hz: "Maximum pitch (Hz)",
  intensity_mean_db: "Mean intensity (dB)",
  intensity_min_db: "Minimum intensity (dB)",
  intensity_max_db: "Maximum intensity (dB)",
  harmonicity_without_silence_db: "Mean harmonics-to-noise ratio (dB)",
  cpps_db: "CPPS (dB)",
};
for (const n of [1, 2, 3, 4, 5]) {
  NAMES[`f${n}_mean_hz`] = `Mean F${n} (Hz)`;
  NAMES[`f${n}_median_hz`] = `Median F${n} (Hz)`;
  NAMES[`f${n}_sd_hz`] = `Standard deviation of F${n} (Hz)`;
  NAMES[`b${n}_median_hz`] = `Median bandwidth of F${n} (Hz)`;
  NAMES[`f${n}_min_hz`] = `Minimum F${n} (Hz)`;
  NAMES[`f${n}_time_of_min_s`] = `Time of minimum F${n} (s)`;
  NAMES[`f${n}_max_hz`] = `Maximum F${n} (Hz)`;
  NAMES[`f${n}_time_of_max_s`] = `Time of maximum F${n} (s)`;
  NAMES[`f${n}_slope_hz_per_s`] = `Slope of F${n} (Hz/s)`;
}
/** From the voice report, which prints few digits: the factor and the tolerance follow what it prints. */
const REPORT: Record<string, [label: string, factor: number, tolerance: number]> = {
  jitter_local_fraction: ["Jitter (local)", 100, 5.1e-4],
  jitter_rap_fraction: ["Jitter (rap)", 100, 5.1e-4],
  jitter_ppq5_fraction: ["Jitter (ppq5)", 100, 5.1e-4],
  jitter_ddp_fraction: ["Jitter (ddp)", 100, 5.1e-4],
  shimmer_local_fraction: ["Shimmer (local)", 100, 5.1e-4],
  shimmer_local_db: ["Shimmer (local, dB)", 1, 5.1e-4],
  shimmer_apq3_fraction: ["Shimmer (apq3)", 100, 5.1e-4],
  shimmer_apq5_fraction: ["Shimmer (apq5)", 100, 5.1e-4],
  shimmer_apq11_fraction: ["Shimmer (apq11)", 100, 5.1e-4],
  shimmer_dda_fraction: ["Shimmer (dda)", 100, 5.1e-4],
  pulses: ["Number of pulses", 1, 0],
  periods: ["Number of periods", 1, 0],
  unvoiced_fraction: ["Fraction of locally unvoiced frames", 100, 5.1e-4],
  voice_breaks: ["Number of voice breaks", 1, 0],
  voice_break_fraction: ["Degree of voice breaks", 100, 5.1e-4],
  nhr: ["Mean noise-to-harmonics ratio", 1, 5.1e-7],
  hnr_voiced_db: ["Mean harmonics-to-noise ratio", 1, 5.1e-4],
  h1_h2_points_db: ["Mean of the points", 1, 5.1e-4],
  h1_h2_curve_db: ["Mean of the curve", 1, 5.1e-4],
};

interface Case {
  file: string;
  range?: [string, string];
  change?: (page: Page) => Promise<void>;
  /** Must be in the script. */
  commands?: string[];
}
const setting = async (page: Page, group: string, label: string, value: string) => {
  await openSettings(page);
  const box = page.locator(".settings details", { has: page.locator("summary", { hasText: group }) });
  if ((await box.getAttribute("open")) === null) await box.locator("summary").click();
  const input = box.getByLabel(label, { exact: true });
  if (value === "off") await input.uncheck();
  else if ((await input.evaluate((e) => e.tagName)) === "SELECT") await input.selectOption({ label: value });
  else {
    await input.fill(value);
    await input.press("Enter");
  }
};
/** The long-term average spectrum, whose bandwidth is in the panel. */
async function average(page: Page, bandwidth?: string): Promise<void> {
  await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
  await page.getByLabel("Type", { exact: true }).selectOption({ label: "Long-term average" });
  if (!bandwidth) return;
  await page.getByLabel("Bandwidth", { exact: true }).fill(bandwidth);
  await page.getByLabel("Bandwidth", { exact: true }).press("Enter");
}

const CASES: Case[] = [
  {
    file: "sentence_female.wav",
    range: ["0.5", "1.5"],
    commands: ["To FormantPath (burg): 0.005, 5, 5500, 0.025, 50, 0.05, 4", "Path finder: 1, 1, 1, 1, 5, 0.035, { 3, 3, 3, 3 }, 1.25", "Extract Formant"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await page.getByLabel("Speaker").selectOption("automatic");
    },
  },
  {
    file: "sentence_male.wav",
    range: ["0.9", "2.4"],
    commands: ["To FormantPath (robust): 0.005, 5, 5000, 0.025, 50, 2, 5, 0.000001, 0.04, 3", "Path finder: 1, 1, 0.5, 1, 5, 0.035"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await page.getByLabel("Speaker").selectOption("male");
      await page.getByLabel("Speaker").selectOption("automatic");
      await setting(page, "Formants", "Method", "Robust");
      await setting(page, "Formants", "Standard deviations", "2");
      await setting(page, "Formants", "Ceiling step fraction", "0.04");
      await setting(page, "Formants", "Steps up and down", "3");
      await setting(page, "Formants", "Stress weight", "0.5");
    },
  },
  {
    file: "voice_low.wav",
    range: ["0.2", "0.8"],
    commands: ["To Formant (sl): 0, 5, 5500, 0.025, 50"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await setting(page, "Formants", "Method", "Split Levinson");
    },
  },
  {
    file: "sentence_female.wav",
    range: ["0.5", "2.1"],
    commands: ["To Formant (keep all): 0, 5, 5500, 0.025, 50"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await setting(page, "Formants", "Method", "Burg, keep all");
    },
  },
  {
    // Rounding decides about frames of this one, so it needs the same sin, cos and exp as Praat.
    file: "voice_high.wav",
    commands: ["To Formant (keep all): 0, 5, 5500, 0.025, 50"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await setting(page, "Formants", "Method", "Burg, keep all");
    },
  },
  { file: "sentence_male.wav" },
  { file: "sentence_male.wav", range: ["0.9", "2.4"] },
  { file: "sentence_female.wav" },
  {
    file: "sentence_female.wav",
    range: ["0.5", "1.5"],
    commands: ["Track: 3, 550, 1650, 2750, 3850, 4950, 1, 1, 1", "To Ltas: 100", '"Hanning (sine-squared)"'],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Least squares");
      await setting(page, "Formants", "Tracks", "3");
      await setting(page, "Spectrogram", "Window shape", "Hanning");
      await average(page);
    },
  },
  { file: "voice_low.wav", range: ["0.2", "0.8"], change: (page) => setting(page, "CPPS", "Fit method", "Robust") },
  {
    file: "sentence_female.wav",
    range: ["0.5", "2.1"],
    change: async (page) => {
      await setting(page, "CPPS", "Fit method", "Robust (Siegel)");
      await setting(page, "CPPS", "Peak interpolation", "None");
    },
  },
  {
    file: "voice_high.wav",
    range: ["0.3", "1.3"],
    commands: ["Track: 2, 700, 1900, 2750, 3850, 4950, 0.5, 1, 3", "To Ltas: 250"],
    change: async (page) => {
      await setting(page, "Pitch", "Method", "Raw cross-correlation");
      await setting(page, "Pitch", "Pitch floor", "100");
      await setting(page, "Pitch", "Octave cost", "0.02");
      await page.getByLabel("Speaker").selectOption("child");
      await setting(page, "Formants", "Window length", "0.03");
      await setting(page, "Formants", "Tracks", "2");
      await setting(page, "Formants", "Reference F1", "700");
      await setting(page, "Formants", "Reference F2", "1900");
      await setting(page, "Formants", "Frequency cost per kHz", "0.5");
      await setting(page, "Formants", "Transition cost per octave", "3");
      await average(page, "250");
      await setting(page, "Intensity", "Pitch floor", "150");
      await setting(page, "Harmonicity", "Method", "Autocorrelation");
      await setting(page, "Harmonicity", "Periods per window", "4.5");
      await setting(page, "CPPS", "Trend line", "Exponential decay");
      await setting(page, "CPPS", "Fit method", "Least squares");
      await setting(page, "CPPS", "Peak interpolation", "Sinc70");
      await setting(page, "Voice quality", "Pitch floor", "90");
    },
  },
];

for (const { file, range, change, commands } of CASES) {
  test.skipIf(!PRAAT)(`${file}${range ? ` ${range.join("-")} s` : ""}${change ? ", changed settings" : ""}`, async () => {
    const { page } = await open(browser, site.app);
    await openFiles(page, file);
    await settled(page);
    if (range) {
      for (const [label, value] of [["Start", range[0]], ["End", range[1]]] as const) {
        await page.getByLabel(label, { exact: true }).fill(value);
        await page.getByLabel(label, { exact: true }).press("Enter");
      }
    }
    await change?.(page);
    await settled(page);
    const [head, row] = (await exported(page, "Measurements")).replace("﻿", "").trim().split("\r\n").map((l) => l.split(","));
    const ours = Object.fromEntries(head!.map((h, i) => [h, row![i]!]));
    await Bun.write(join(folder, "script.praat"), await exported(page, "Praat script"));
    await copyFile(join(AUDIO, file), join(folder, file));
    const script = await Bun.file(join(folder, "script.praat")).text();
    // What the case switches on has to be in the script, or nothing of it is compared.
    for (const command of commands ?? []) expect(script).toContain(command);
    const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "script.praat")], { timeout: 60_000 });
    expect(run.stderr.toString()).toBe("");
    const lines = run.stdout.toString().split("\n");

    let worst = { id: "", difference: 0, ours: "", praat: "" };
    let compared = 0;
    const undefinedIn = (s: string) => s === "--undefined--" || s === "undefined";
    for (const [id, name] of Object.entries(NAMES)) {
      const praat = lines.find((l) => l.startsWith(`${name}\t`))!.split("\t")[1]!;
      compared++;
      // Praat gives the time of a minimum that it calls undefined, at the bottom of a parabola below 0 Hz.
      if (undefinedIn(praat) || (/_time_of_m/.test(id) && ours[id.replace("_time_of", "").replace(/_s$/, "_hz")] === "")) {
        expect([id, ours[id]]).toEqual([id, ""]);
        continue;
      }
      let [difference, tolerance] = [Math.abs(Number(ours[id]) - Number(praat)), 1e-6];
      const unsteady = id === "cpps_db" && !change;
      if (unsteady) {
        // With its standard fit, "Robust slow", Praat does not repeat its value (see parity/scripts/cepstrum_settings.praat).
        tolerance = 0.6;
        compared--;
      } else if (id === "harmonicity_without_silence_db") tolerance = 1e-5;
      // As far as an error of the frequencies turns the line.
      else if (id.endsWith("_hz_per_s")) difference *= Number(ours.duration_s) / Number(ours[`${id.slice(0, 2)}_mean_hz`]);
      else if (id.endsWith("_hz")) {
        // Relative; standard deviations relative to the mean, whose error they inherit.
        const mean = id.replace(/_sd_/, "_mean_");
        difference /= Number(ours[mean]);
        if (id.startsWith("b")) tolerance = 1e-5;
      }
      if (!unsteady && difference > worst.difference) worst = { id, difference, ours: ours[id]!, praat };
      expect([id, difference <= tolerance || difference]).toEqual([id, true]);
    }
    for (const [id, [name, factor, tolerance]] of Object.entries(REPORT)) {
      const praat = lines.find((l) => l.trim().startsWith(`${name}:`))!.split(": ")[1]!;
      if (undefinedIn(praat)) expect([id, ours[id]]).toEqual([id, ""]);
      else {
        const difference = Math.abs(Number(ours[id]) * factor - parseFloat(praat));
        expect([id, difference <= tolerance || difference]).toEqual([id, true]);
      }
    }
    if (await page.getByLabel("Bandwidth", { exact: true }).count()) {
      const praat = lines.flatMap((l) => {
        const [, frequency, level] = /^Long-term average at ([\d.]+) Hz \(dB\/Hz\)\t(\S+)$/.exec(l) ?? [];
        return level ? [[Number(frequency), Number(level)]] : [];
      });
      const own = (await exported(page, "Long-term average")).trim().split("\r\n").slice(1).map((l) => l.split(",").map(Number));
      expect(own.length).toBe(praat.length);
      expect(own.length).toBeGreaterThan(20);
      const loudest = Math.max(...praat.map(([, level]) => level!));
      let most = 0;
      own.forEach(([frequency, level], i) => {
        expect(frequency).toBeCloseTo(praat[i]![0]!, 6);
        if (praat[i]![1]! > loudest - 100) most = Math.max(most, Math.abs(level! - praat[i]![1]!));
      });
      expect(most).toBeLessThan(1e-6);
      console.log(`${file}: long-term average, largest difference ${most.toExponential(1)} dB in ${own.length} bands`);
    }
    console.log(`${file}${range ? ` ${range.join("-")} s` : ""}: largest difference ${worst.difference.toExponential(1)} (${worst.id}: ${worst.ours}, Praat ${worst.praat}) of ${compared} full-precision values`);
  }, 40_000);
}

test.skipIf(!PRAAT)("the plane: F1 to F4 of every labelled vowel of the sample, as medians of the middle half and at the middle", async () => {
  const { page } = await open(browser, `${site.app}#sample=batch&vowels`);
  await page.waitForFunction(() => document.querySelectorAll(".vowel-table tbody tr").length === 14);
  const samples = join(import.meta.dir, "../samples/batch");
  for (const part of ["Median, middle half", "At the middle"]) {
    if (part === "At the middle") {
      await page.locator(".panel .settings .more").click();
      await page.getByLabel("Formants", { exact: true }).selectOption({ label: part });
      await page.waitForTimeout(1500);
    }
    const rows = (await exported(page, "Vowels (CSV)")).trim().split("\r\n").slice(1).map((l) => l.split(","));
    expect(rows.length).toBe(54);
    const script = ['writeInfo: ""'];
    for (const file of new Set(rows.map((r) => r[0]!))) {
      script.push(`sound = Read from file: "${join(samples, file)}"`, "formant = To Formant (burg): 0, 5, 5500, 0.025, 50");
      for (const [, , , start, end] of rows.filter((r) => r[0] === file)) {
        script.push(`start = ${start}`, `end = ${end}`, "for n to 4");
        script.push(part === "At the middle"
          ? '    value = Get value at time: n, (start + end) / 2, "hertz", "linear"'
          : '    value = Get quantile: n, start + (end - start) / 4, end - (end - start) / 4, "hertz", 0.5');
        script.push('    appendInfo: value, " "', "endfor", 'appendInfoLine: ""');
      }
    }
    await Bun.write(join(folder, "vowels.praat"), script.join("\n"));
    const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "vowels.praat")], { timeout: 60_000 });
    expect(run.stderr.toString()).toBe("");
    const praat = run.stdout.toString().trim().split("\n").map((l) => l.trim().split(" "));
    expect(praat.length).toBe(54);
    let [worst, compared] = [0, 0];
    rows.forEach((row, i) => {
      for (let n = 0; n < 4; n++) {
        const [ours, theirs] = [row[6 + n]!, praat[i]![n]!];
        if (theirs === "--undefined--") expect([row[0], row[3], ours]).toEqual([row[0], row[3], ""]);
        else {
          const difference = Math.abs(Number(ours) - Number(theirs)) / Number(theirs);
          worst = Math.max(worst, difference);
          compared++;
          expect([row[0], row[3], n + 1, difference <= 1e-6 || difference]).toEqual([row[0], row[3], n + 1, true]);
        }
      }
    });
    console.log(`Vowels, ${part.toLowerCase()}: largest relative difference ${worst.toExponential(1)} in ${compared} formants`);
  }
}, 60_000);

test.skipIf(!PRAAT)("moving formants: the medians shown are Praat's, Praat finds the new ones in the result, and the rest is as recorded", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman&formants`);
  await page.waitForFunction(() => document.querySelectorAll(".formant-medians input").length === 5);
  const original = join(import.meta.dir, "../samples/sentence_woman.wav");
  const result = join(folder, "result.wav");
  // "aa" of "following", "ao" of "shore" and "ey" of "lake", with targets for F1 and F2.
  const vowels = [[0.55575, 0.64325, 650, 1600], [1.2245, 1.387, 480, 1100], [1.7745, 1.9245, 330, 2850]] as const;
  const shown: number[][] = [];
  for (const [from, to, ...targets] of vowels) {
    for (const [label, v] of [["End", to], ["Start", from]] as const) {
      await page.getByLabel(label, { exact: true }).fill(String(v));
      await page.getByLabel(label, { exact: true }).press("Enter");
    }
    shown.push((await page.locator(".formant-medians .original").allInnerTexts()).map(Number));
    for (const [i, hz] of targets.entries()) {
      await page.getByLabel(`New F${i + 1}, Hz`).fill(String(hz));
      await page.getByLabel(`New F${i + 1}, Hz`).press("Enter");
      await page.waitForFunction(([i, hz]) => document.querySelectorAll<HTMLInputElement>(".formant-medians input")[i]!.value === String(hz), [i, hz] as const);
    }
  }
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: "Save result as WAV" }).click();
  await copyFile((await (await waiting).path())!, result);
  await page.waitForFunction(() => document.querySelector(".measured")?.textContent !== "");
  const measured = (await page.locator(".formant-medians .measured").allInnerTexts()).map(Number);

  const script = ['writeInfo: ""'];
  for (const file of [original, result]) {
    script.push(`Read from file: "${file}"`, "To Formant (burg): 0, 5, 5500, 0.025, 50");
    for (const [from, to] of vowels) script.push("for n to 5", `    value = Get quantile: n, ${from}, ${to}, "hertz", 0.5`, '    appendInfo: value, " "', "endfor", 'appendInfoLine: ""');
  }
  await Bun.write(join(folder, "formants.praat"), script.join("\n"));
  const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "formants.praat")], { timeout: 60_000 });
  expect(run.stderr.toString()).toBe("");
  const praat = run.stdout.toString().trim().split("\n").map((l) => l.trim().split(" ").map(Number));
  expect(shown).toEqual(praat.slice(0, 3).map((row) => row.map(Math.round)));
  const found = praat.slice(3);
  console.log(`Formants moved: ${vowels.map(([, , f1, f2], i) => `F1 to ${f1}: ${found[i]![0]!.toFixed(0)}, F2 to ${f2}: ${found[i]![1]!.toFixed(0)}`).join("; ")}`);
  vowels.forEach(([, , f1, f2], i) => {
    expect(Math.abs(found[i]![0]! - f1)).toBeLessThan(75);
    expect(Math.abs(found[i]![1]! / f2 - 1)).toBeLessThan(0.08);
  });

  // Of the vowel that is still selected. The file has 16 bits, the recording that the app measures has more.
  measured.forEach((hz, n) => expect(Math.abs(hz - found.at(-1)![n]!)).toBeLessThan(1));

  // Up to the first vowel, every sample is as in the file.
  const samples = async (path: string) => {
    const bytes = await Bun.file(path).arrayBuffer();
    const at = Buffer.from(bytes).indexOf("data") + 8;
    return new Int16Array(bytes.slice(at, at + 2 * Math.floor(0.55 * 16000)));
  };
  expect(await samples(result)).toEqual(await samples(original));
}, 60_000);

/** Runs a script; one list of numbers for each line that it prints. */
async function praat(lines: string[]): Promise<number[][]> {
  await Bun.write(join(folder, "numbers.praat"), ['writeInfo: ""', ...lines].join("\n"));
  const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "numbers.praat")], { timeout: 60_000 });
  expect(run.stderr.toString()).toBe("");
  return run.stdout.toString().trim().split("\n").map((l) => l.trim().split(" ").map(Number));
}
const numbers = (csv: string) => csv.replace("\uFEFF", "").trim().split("\r\n").slice(1).map((l) => l.split(",").map((x) => (x === "" ? NaN : Number(x))));

test.skipIf(!PRAAT)("the ceilings for a selection: their stress is Praat's, one is used in the stretch, and the rest stays", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman`);
  await settled(page);
  const before = numbers(await exported(page, "Formant tracks"));
  const [from, to] = [1.2245, 1.387];
  for (const [label, v] of [["End", to], ["Start", from]] as const) {
    await page.getByLabel(label, { exact: true }).fill(String(v));
    await page.getByLabel(label, { exact: true }).press("Enter");
  }
  await page.getByRole("button", { name: "Ceiling for this selection" }).click();
  const rows = page.locator(".ceilings tbody tr");
  await rows.nth(8).waitFor();
  const shown = (await rows.allInnerTexts()).map((t) => t.trim().split(/\s+/));
  const sound = `Read from file: "${join(import.meta.dir, "../samples/sentence_woman.wav")}"`;
  const theirs = await praat([
    sound, "To FormantPath (burg): 0.00625, 5, 5500, 0.025, 50, 0.05, 4", `stress# = List stress of candidates: ${from}, ${to}, { 3, 3, 3 }, 1.25`,
    "for i to 9", "    ceiling = 5500 * exp (0.05 * (i - 5))", '    appendInfoLine: ceiling, " ", stress# [i]', "endfor",
  ]);
  expect(shown.map(([hz, stress]) => [hz, stress])).toEqual(theirs.map(([hz, stress]) => [hz!.toFixed(0), stress!.toFixed(1)]));
  const best = theirs.reduce((a, b, i) => (b[1]! < theirs[a]![1]! ? i : a), 0);
  expect(shown.findIndex((r) => r[2] === "lowest")).toBe(best);

  await rows.nth(best).locator("input").check();
  await page.getByText(/Ceiling chosen by hand in 1 stretch/).waitFor();
  await settled(page);
  await page.waitForTimeout(500);
  const [head, row] = (await exported(page, "Measurements")).replace("\uFEFF", "").trim().split("\r\n").map((l) => l.split(","));
  await page.keyboard.press("Escape");
  await settled(page);
  const after = numbers(await exported(page, "Formant tracks"));
  expect(after.length).toBe(before.length);
  let changed = 0;
  before.forEach((row, i) => {
    const time = row[0]!;
    if (time < from || time > to) expect(after[i]!.slice(0, -1)).toEqual(row);
    else if (after[i]!.slice(0, -1).join() !== row.join()) changed++;
  });
  expect(changed).toBeGreaterThan(20);
  const own = await praat([sound, `To Formant (burg): 0.00625, 5, ${theirs[best]![0]}, 0.025, 50`, "for n to 4", `    value = Get quantile: n, ${from}, ${to}, "hertz", 0.5`, '    appendInfo: value, " "', "endfor"]);
  // Medians: a mean also depends on the frames beside the range.
  own[0]!.forEach((hz, n) => expect(Math.abs(Number(row![head!.indexOf(`f${n + 1}_median_hz`)]) / hz - 1)).toBeLessThan(1e-6));
}, 60_000);

test.skipIf(!PRAAT)("linear prediction: spectrum, formants and vocal tract at the middle of a selection", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman`);
  await settled(page);
  for (const [label, v] of [["End", 1.387], ["Start", 1.2245]] as const) {
    await page.getByLabel(label, { exact: true }).fill(String(v));
    await page.getByLabel(label, { exact: true }).press("Enter");
  }
  await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
  await page.getByLabel("Type", { exact: true }).selectOption({ label: "Linear prediction" });
  await page.locator(".tract").waitFor();
  await page.waitForTimeout(300);
  const formants = (await page.locator(".measurements details tbody tr").allInnerTexts()).map((t) => t.trim().split(/\s+/).slice(1).map(Number));
  const spectrum = numbers(await exported(page, "Linear prediction"));
  const tract = numbers(await exported(page, "Vocal tract"));
  const time = (1.2245 + 1.387) / 2;
  const theirs = await praat([
    `Read from file: "${join(import.meta.dir, "../samples/sentence_woman.wav")}"`, "Resample: 11000, 50", "lpc = To LPC (burg): 10, 0.025, 0.005, 50",
    `To Spectrum (slice): ${time}, 20, 0, 50`, "To Ltas (1-to-1)", "n = Get number of bins", "for i to n", "    f = Get frequency from bin number: i", "    db = Get value in bin: i", '    appendInfo: f, " ", db, " "', "endfor", 'appendInfoLine: ""',
    "selectObject: lpc", `To VocalTract (slice): ${time}, 0.17`, "To Matrix", "n = Get number of columns", "for i to n", '    appendInfo: object [selected (), 1, i], " "', "endfor", 'appendInfoLine: ""',
    "selectObject: lpc", `frame = Get frame number from time: ${time}`, "To Formant", "t = Get time from frame number: round (frame)", "for n to 5", '    f = Get value at time: n, t, "hertz", "linear"', '    b = Get bandwidth at time: n, t, "hertz", "linear"', '    appendInfo: f, " ", b, " "', "endfor",
  ]);
  const pairs = (list: number[]) => list.flatMap((_, i) => (i % 2 ? [] : [[list[i]!, list[i + 1]!]]));
  const levels = pairs(theirs[0]!);
  expect(spectrum.length).toBe(levels.length);
  const most = Math.max(...spectrum.map(([, db], i) => Math.abs(db! - levels[i]![1]!)));
  expect(most).toBeLessThan(1e-6);
  expect(tract.length).toBe(theirs[1]!.length);
  const area = Math.max(...tract.map(([, , a], i) => Math.abs(a! / theirs[1]![i]! - 1)));
  expect(area).toBeLessThan(1e-6);
  expect(formants).toEqual(pairs(theirs[2]!).map(([f, b]) => [Math.round(f!), Math.round(b!)]));
  console.log(`Linear prediction: largest difference ${most.toExponential(1)} dB in ${levels.length} bins; areas ${area.toExponential(1)} relative`);
}, 60_000);

const intervalsIn = (text: string) => [...text.matchAll(/intervals \[\d+\]:\s+xmin = \S+\s+xmax = (\S+)\s+text = "(.*)"/g)].map((m) => [Number(Number(m[1]).toFixed(9)), m[2]!]);

test.skipIf(!PRAAT)("labels: zero crossings, replaced texts and extracted parts", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman`);
  await settled(page);
  const from = join(import.meta.dir, "../samples/sentence_woman");
  await page.locator(".tier-head").getByRole("button", { name: "phones" }).click();
  await page.getByRole("menuitem", { name: "Move boundaries to zero crossings" }).click();
  await page.waitForFunction(() => !document.querySelector<HTMLButtonElement>("button[aria-label=Undo]")!.disabled);
  await page.keyboard.press("Control+f");
  await page.getByLabel("Tier", { exact: true }).selectOption({ label: "phones" });
  await page.getByRole("searchbox").fill("a");
  await page.getByLabel("Replace with").fill("o");
  await page.getByRole("button", { name: "Replace all" }).click();
  await page.waitForTimeout(200);
  const grid = async () => [...(await exported(page, "TextGrid")).split("item [2]:")[1]!.matchAll(/xmin = (\S+)\s+xmax = (\S+)\s+text = "(.*)"/g)].map((m) => [Number(m[1]), Number(m[2]), m[3]!] as const);
  const ours = await grid();

  await page.getByRole("searchbox").fill("");
  const waiting = page.waitForEvent("download");
  await page.getByRole("button", { name: /^Save 21 parts/ }).click();
  const zip = await zipFolder(new Blob([await Bun.file((await (await waiting).path())!).arrayBuffer()]), "parts.zip");
  const files = (await zip.list()).filter((f) => f.path.endsWith(".wav")).map((f) => f.path);
  await exported(page, "TextGrid").then((text) => Bun.write(join(folder, "moved.TextGrid"), text));

  const script = [
    'writeInfo: ""', `sound = Read from file: "${from}.wav"`, `before = Read from file: "${from}.TextGrid"`,
    'Replace interval texts: 2, 1, 0, "a", "o", "literals"', "n = Get number of intervals: 2", "for i to n",
    "    selectObject: before", "    end = Get end time of interval: 2, i", "    text$ = Get label of interval: 2, i",
    "    if i < n", "        selectObject: sound", "        end = Get nearest zero crossing: 1, end", "    endif",
    '    appendInfoLine: end, tab$, text$', "endfor", 'appendInfoLine: "parts"',
    `after = Read from file: "${join(folder, "moved.TextGrid")}"`, "selectObject: sound, after", 'Extract non-empty intervals: 2, "no"',
    "part# = selected# ()", "for i to size (part#)", "    selectObject: part# [i]", "    n = Get number of samples", '    appendInfo: n, " "', "    for k to n",
    "        appendInfo: round (32768 * object [part# [i], 1, k]), \" \"", "    endfor", 'appendInfoLine: ""', "endfor",
    // The TextGrid of the fifth part, "f", with both tiers.
    'appendInfoLine: "grid"', "selectObject: after", "t1 = Get start time of interval: 2, 6", "t2 = Get end time of interval: 2, 6", 'Extract part: t1, t2, "no"',
    "for tier to 2", "    n = Get number of intervals: tier", "    for i to n", "        end = Get end time of interval: tier, i", "        text$ = Get label of interval: tier, i", "        appendInfoLine: end, tab$, text$", "    endfor", "endfor",
  ];
  await Bun.write(join(folder, "labels.praat"), script.join("\n"));
  const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "labels.praat")], { timeout: 60_000 });
  expect(run.stderr.toString()).toBe("");
  const [list, rest] = run.stdout.toString().split("parts\n") as [string, string];
  const [parts, cut] = rest.split("grid\n") as [string, string];
  const theirs = list.trimEnd().split("\n").map((l) => l.split("\t"));
  expect(ours.map((v) => v[2])).toEqual(theirs.map((v) => v[1] ?? ""));
  const most = Math.max(...ours.map((v, i) => Math.abs(v[1] - Number(theirs[i]![0]))));
  expect(most).toBeLessThan(1e-9);
  expect(ours.slice(1).every((v, i) => v[0] === ours[i]![1])).toBe(true);

  const samples = (b: ArrayBuffer) => [...new Int16Array(b.slice(Buffer.from(b).indexOf("data") + 8))];
  const theirParts = parts.trimEnd().split("\n").map((l) => l.trim().split(" ").map(Number));
  expect(files.length).toBe(theirParts.length);
  for (const [i, f] of files.entries()) {
    const own = samples(await (await zip.read(f)).arrayBuffer());
    expect([f, own.length, own.join() === theirParts[i]!.slice(1).join()]).toEqual([f, theirParts[i]![0]!, true]);
  }
  const fifth = intervalsIn(await (await zip.read(files[4]!.replace(".wav", ".TextGrid"))).text());
  expect(fifth).toEqual(cut.trimEnd().split("\n").map((l) => l.split("\t")).map(([end, text]) => [Number(Number(end).toFixed(9)), text ?? ""]));
  console.log(`Labels: ${theirs.length} boundaries at zero crossings, largest difference ${most.toExponential(1)} s; ${files.length} parts with the same samples`);
}, 60_000);

test.skipIf(!PRAAT)("corrected pitch: Praat reads the file and gives the numbers of the panel", async () => {
  const { page } = await open(browser, `${site.app}#sample=man`);
  await settled(page);
  const select = async (from: string, to: string) => {
    for (const [label, v] of [["End", to], ["Start", from]] as const) {
      await page.getByLabel(label, { exact: true }).fill(v);
      await page.getByLabel(label, { exact: true }).press("Enter");
    }
  };
  const press = (name: string) => page.getByRole("button", { name, exact: true }).click();
  await press("Correct pitch");
  await select("0.5", "0.6");
  await press("Octave down");
  await page.getByText(/frames corrected/).waitFor();
  await page.keyboard.press("Escape");
  await press("Smooth");
  await page.getByText(/changed by 1 command/).waitFor();
  await settled(page);
  const [head, row] = (await exported(page, "Measurements")).replace("﻿", "").trim().split("\r\n").map((l) => l.split(","));
  const ours = Object.fromEntries(head!.map((h, i) => [h, row![i]!]));
  await Bun.write(join(folder, "sentence_man.Pitch"), await exported(page, "Corrected pitch"));
  await copyFile(join(import.meta.dir, "../samples/sentence_man.wav"), join(folder, "sentence_man.wav"));
  await Bun.write(join(folder, "corrected.praat"), await exported(page, "Praat script"));
  const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "corrected.praat")], { timeout: 60_000 });
  expect(run.stderr.toString()).toBe("");
  const lines = run.stdout.toString().split("\n");
  let worst = 0;
  for (const [id, name] of Object.entries({
    pitch_mean_hz: "Mean pitch (Hz)", pitch_median_hz: "Median pitch (Hz)", pitch_sd_hz: "Standard deviation of pitch (Hz)", pitch_min_hz: "Minimum pitch (Hz)", pitch_max_hz: "Maximum pitch (Hz)",
    pitch_slope_hz_per_s: "Mean absolute slope of pitch (Hz/s)", pitch_slope_without_octave_jumps_st_per_s: "Slope of pitch without octave jumps (st/s)",
  })) {
    const praat = Number(lines.find((l) => l.startsWith(`${name}\t`))!.split("\t")[1]);
    const difference = Math.abs(Number(ours[id]) / praat - 1);
    worst = Math.max(worst, difference);
    expect([id, difference < 1e-6 || difference]).toEqual([id, true]);
  }
  console.log(`Corrected pitch: largest relative difference ${worst.toExponential(1)}`);
}, 60_000);

/** All samples of a 16-bit mono WAV file. */
const samplesOf = (b: ArrayBuffer) => [...new Int16Array(b.slice(Buffer.from(b).indexOf("data") + 8))];

test.skipIf(!PRAAT)("the edited sound: the same samples as Praat's commands give", async () => {
  const { page } = await open(browser, `${site.app}#sample=woman&edit`);
  await page.locator(".point-buttons").first().waitFor();
  await page.getByLabel("Edit", { exact: true }).selectOption("sound");
  const press = (name: string) => page.getByRole("button", { name, exact: true }).click();
  let steps = 0;
  const stepped = () => page.waitForFunction((n) => document.querySelectorAll(".steps li").length === n, ++steps);
  const select = async (from: number, to: number) => {
    await page.locator("#tracks").focus();
    await page.keyboard.press("Escape");
    for (const label of from === to ? ["Start", "End"] : ["Start", "End", "Start"]) {
      await page.getByLabel(label, { exact: true }).fill(String(label === "End" ? to : from));
      await page.getByLabel(label, { exact: true }).press("Enter");
    }
  };
  // Praat rounds nothing to zero crossings in a script.
  await page.getByLabel("At zero crossings").uncheck();
  await select(1.2245, 1.387);
  await press("Cut");
  await stepped();
  await select(0.5, 0.5);
  await press("Paste");
  await stepped();
  await select(1, 1.4);
  await press("Reverse");
  await stepped();
  await page.getByLabel("Change level, dB").fill("-6");
  await press("Change level");
  await stepped();
  await page.locator("#tracks").focus();
  await page.keyboard.press("Escape");
  await page.locator("summary", { hasText: "Filter everything" }).click();
  await page.getByLabel("To", { exact: true }).fill("2000");
  await press("Filter");
  await stepped();
  const waiting = page.waitForEvent("download");
  await press("Save as WAV");
  const ours = samplesOf(await Bun.file((await (await waiting).path())!).arrayBuffer());

  const run = async (lines: string[]) => {
    await Bun.write(join(folder, "edit.praat"), ['writeInfo: ""', ...lines].join("\n"));
    const r = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "edit.praat")], { timeout: 60_000 });
    expect(r.stderr.toString()).toBe("");
    return r.stdout.toString().trim().split(/\s+/).map(Number);
  };
  const part = (of: string, name: string, from: string, to: string) => [`selectObject: ${of}`, `${name} = Extract part: ${from}, ${to}, "rectangular", 1, "no"`];
  const theirs = await run([
    `whole = Read from file: "${join(import.meta.dir, "../samples/sentence_woman.wav")}"`, "end = Get total duration",
    ...part("whole", "a", "0", "1.2245"), ...part("whole", "clip", "1.2245", "1.387"), ...part("whole", "b", "1.387", "end"),
    // Concatenate takes them in the order of the list of objects.
    "selectObject: a, b", "cut = Concatenate", "end = Get total duration",
    ...part("cut", "c", "0", "0.5"), "selectObject: clip", 'clip2 = Copy: "clip"', ...part("cut", "d", "0.5", "end"),
    "selectObject: c, clip2, d", "all = Concatenate",
    "n = Get number of samples", "first = ceiling (1 * 16000 + 0.5)", "last = floor (1.4 * 16000 + 0.5)",
    'source = Copy: "source"', "selectObject: all", "Formula: ~ if col >= first and col <= last then object [source, 1, first + last - col] * 10 ^ (-6 / 20) else self fi",
    "Filter (pass Hann band): 500, 2000, 100", "n = Get number of samples", "for i to n", '    appendInfo: 32768 * object [selected (), 1, i], " "', "endfor",
  ]);
  expect(ours.length).toBe(theirs.length);
  const most = ours.reduce((m, x, i) => Math.max(m, Math.abs(x - theirs[i]!)), 0);
  console.log(`Edited sound: ${ours.length} samples, largest difference ${most.toFixed(3)} steps of 16 bits`);
  // Our file is rounded to whole steps.
  expect(most).toBeLessThan(0.51);
}, 60_000);

test.skipIf(!PRAAT)("pauses: the intervals of Praat's two commands", async () => {
  const { page } = await open(browser, `${site.app}#sample=man`);
  await settled(page);
  await page.locator(".annotation").getByRole("button", { name: "Add tier" }).click();
  await page.getByRole("menuitem", { name: "Pauses" }).click();
  const read = async () => {
    await page.waitForTimeout(700);
    return [...(await exported(page, "TextGrid")).split("item [3]:")[1]!.matchAll(/xmin = \S+\s+xmax = (\S+)\s+text = "(.*)"/g)].map((m) => [Number(Number(m[1]).toFixed(9)), m[2]!]);
  };
  const type = async (label: string, value: string) => {
    await page.locator(".pauses").getByLabel(label, { exact: true }).fill(value);
    await page.locator(".pauses").getByLabel(label, { exact: true }).press("Enter");
  };
  await type("Threshold", "-12");
  await type("Shortest pause", "0.02");
  await type("Shortest sound", "0.03");
  const byLoudness = await read();
  await page.locator(".pauses").getByLabel("Find", { exact: true }).selectOption("noise");
  await type("Flatness threshold", "-14");
  await type("Shortest pause", "0.03");
  await type("Shortest speech", "0.02");
  const inNoise = await read();
  const list = "n = Get number of intervals: 1\nfor i to n\n    end = Get end time of interval: 1, i\n    text$ = Get label of interval: 1, i\n    appendInfoLine: end, tab$, text$\nendfor";
  await Bun.write(join(folder, "pauses.praat"), [
    'writeInfo: ""', `sound = Read from file: "${join(import.meta.dir, "../samples/sentence_man.wav")}"`,
    'To TextGrid (silences): 100, 0, -12, 0.02, 0.03, "silent", "sounding"', list, 'appendInfoLine: "next"',
    "selectObject: sound", 'To TextGrid (speech activity, LTSF): 0, 0.3, 0.1, 70, 6000, -14, -35, 0.03, 0.02, "non-speech", "speech"', list,
  ].join("\n"));
  const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "pauses.praat")], { timeout: 60_000 });
  expect(run.stderr.toString()).toBe("");
  const theirs = run.stdout.toString().split("next\n").map((t) => t.trimEnd().split("\n").map((l) => l.split("\t")).map(([end, text]) => [Number(Number(end).toFixed(9)), text!]));
  expect(byLoudness).toEqual(theirs[0]!);
  expect(inNoise).toEqual(theirs[1]!);
  expect(Math.min(byLoudness.length, inNoise.length)).toBeGreaterThan(3);
  console.log(`Pauses: ${byLoudness.length} and ${inNoise.length} intervals`);
}, 60_000);

test.skipIf(!PRAAT)("bands, slopes, trends and the glottal-to-noise excitation ratio of the exported table", async () => {
  const { page } = await open(browser, `${site.app}#sample=man`);
  await settled(page);
  for (const [label, v] of [["End", "1.2"], ["Start", "0.4"]] as const) {
    await page.getByLabel(label, { exact: true }).fill(v);
    await page.getByLabel(label, { exact: true }).press("Enter");
  }
  // The whole voice report, with the excitation ratio.
  await page.locator("section", { has: page.getByRole("heading", { name: "Voice quality" }) }).getByRole("button", { name: "More" }).click();
  await page.locator(".measurements summary", { hasText: "Spectrum" }).click();
  await page.getByLabel("Type", { exact: true }).selectOption("average");
  await copyFile(join(import.meta.dir, "../samples/sentence_man.wav"), join(folder, "sentence_man.wav"));
  for (const voice of [false, true]) {
    await page.getByLabel("Average of").selectOption(voice ? "voice" : "all");
    await page.waitForTimeout(500);
    if (!voice) await page.getByRole("button", { name: "More values of the spectrum" }).click();
    else {
      await page.getByLabel("Low band, from, Hz").fill("150");
      await page.getByLabel("Low band, from, Hz").press("Enter");
      await page.getByLabel("Straight over").selectOption({ label: "Its logarithm" });
      await page.getByLabel("Fit", { exact: true }).selectOption({ label: "Least squares" });
    }
    await page.waitForFunction(() => [...document.querySelectorAll("tr")].some((r) => /excitation ratio\s*0\.\d/.test(r.textContent!)));
    await page.waitForTimeout(500);
    const [head, row] = (await exported(page, "Measurements")).replace("\uFEFF", "").trim().split("\r\n").map((l) => l.split(","));
    const ours = Object.fromEntries(head!.map((h, i) => [h, Number(row![i])]));
    await Bun.write(join(folder, "more.praat"), await exported(page, "Praat script"));
    const run = Bun.spawnSync([PRAAT!, "--no-pref-files", "--no-plugins", "--run", join(folder, "more.praat")], { timeout: 60_000 });
    expect(run.stderr.toString()).toBe("");
    const out = run.stdout.toString();
    const value = (name: string) => Number(out.split("\n").find((l) => l.startsWith(`${name}\t`))?.split("\t")[1]);
    const trend = (name: string) => Number(out.match(new RegExp(`${name}: (\\S+)`))?.[1]);
    const theirs = {
      band_energy_pa2_s: value("Energy of the band (Pa2 s)"), band_density_pa2_per_hz2: value("Density in the band (Pa2/Hz2)"),
      band_energy_difference_db: value("High minus low band, energy (dB)"), band_density_difference_db: value("High minus low band, density (dB)"),
      ltas_slope_db: value("LTAS slope (dB)"), ltas_peak_height_db: value("LTAS peak height (dB)"), ltas_trend_slope: trend("Slope"), ltas_trend_offset_db: trend("Offset"),
      gne: value("Glottal-to-noise excitation ratio"),
    };
    let worst = 0;
    for (const [id, praat] of Object.entries(theirs)) {
      const difference = Math.abs(ours[id]! / praat - 1);
      worst = Math.max(worst, difference);
      expect([voice, id, difference < 1e-5 || `${ours[id]} ${praat}`]).toEqual([voice, id, true]);
    }
    console.log(`Spectrum and excitation, average of ${voice ? "voice" : "everything"}: largest relative difference ${worst.toExponential(1)}`);
  }
}, 90_000);

test.skipIf(!PRAAT)("bark, mel, cochleagram and MFCC as tables", async () => {
  const { page } = await open(browser, `${site.app}#sample=man`);
  await settled(page);
  await openSettings(page);
  await page.locator(".settings summary", { hasText: "Spectrogram" }).click();
  const matrix = (command: string) => [
    "selectObject: sound", command, ...(command.includes("Cochleagram") ? ["To Matrix"] : ['To Matrix: "yes"']), "matrix = selected ()", "nx = Get number of columns", "ny = Get number of rows",
    "for i to nx", "    for k to ny", '        appendInfo: object [matrix, k, i], " "', "    endfor", 'appendInfoLine: ""', "endfor",
  ];
  const cases: [picture: string, name: string, script: string[]][] = [
    ["bark", "Bark spectrogram", matrix("To BarkSpectrogram: 0.015, 0.005, 1, 1, 0")],
    ["mel", "Mel spectrogram", matrix("To MelSpectrogram: 0.015, 0.005, 100, 100, 0")],
    ["cochleagram", "Cochleagram", matrix("To Cochleagram: 0.01, 0.1, 0.03, 0.03")],
    ["mfcc", "MFCC", [
      "selectObject: sound", "To MFCC: 12, 0.015, 0.005, 100, 100, 0", "nx = Get number of frames",
      "for i to nx", "    c = Get c0 value in frame: i", '    appendInfo: c, " "', "    for k to 12", "        c = Get value: i, k", '        appendInfo: c, " "', "    endfor", '    appendInfoLine: ""', "endfor",
    ]],
  ];
  for (const [picture, name, script] of cases) {
    await page.getByLabel("Show", { exact: true }).selectOption(picture);
    const ours = numbers(await exported(page, `${name} (CSV)`)).map((r) => r.slice(1));
    const theirs = await praat([`sound = Read from file: "${join(import.meta.dir, "../samples/sentence_man.wav")}"`, ...script]);
    expect([picture, ours.length, ours[0]!.length]).toEqual([picture, theirs.length, theirs[0]!.length]);
    let most = 0;
    const loudest = Math.max(...theirs.flat());
    // In dB, what is 200 dB softer than the loudest is rounding only.
    ours.forEach((r, i) => r.forEach((v, k) => theirs[i]![k]! > loudest - 200 && (most = Math.max(most, Math.abs(v - theirs[i]![k]!)))));
    console.log(`${name}: ${ours.length} x ${ours[0]!.length} values, largest difference ${most.toExponential(1)}`);
    // Pictures hold single precision.
    expect(most).toBeLessThan(1e-4);
  }
}, 90_000);
