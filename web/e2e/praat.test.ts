// The numbers that the app exports, against Praat running the script that the app exports.
// Needs PRAAT (a Praat 7 executable) and a build of the app.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { copyFile, mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import type { Browser, Page } from "playwright-core";
import { AUDIO, launch, open, openFiles, openSettings, serve, settled } from "./harness";

const { PRAAT, TMPDIR = "/tmp" } = process.env;
let browser: Browser;
let site: ReturnType<typeof serve>;
let folder: string;
beforeAll(async () => {
  site = serve();
  browser = await launch();
  folder = await mkdtemp(join(TMPDIR, "praatrs-"));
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

/**
 * Frames in the range, or in the whole file, whose formants Praat itself changes with loudness. They come from
 * Praat's own list, made for the standard settings. The browser rounds sin and cos differently, which such
 * frames magnify, so statistics over them are left out (docs/SPEC.md, "Agreement with Praat").
 */
async function arbitraryFormants(file: string, range: [string, string] | null | undefined): Promise<number> {
  if (range === null) return 0;
  const expected = join(AUDIO, "../expected");
  const name = file.replace(".wav", ".txt");
  const setting = (await Bun.file(join(expected, "formant", name)).text()).split("\n", 1)[0]!.split(/\s/);
  expect(setting.slice(1, 6)).toEqual(["0", "5", "5500", "0.025", "50"]);
  const [dx, x1] = [Number(setting[7]), Number(setting[8])];
  const frames = (await Bun.file(join(expected, "arbitrary_formant", name)).text())
    .split("\n")
    .map((l) => l.split("\t"))
    .filter((l) => l[1] === "1")
    .map((l) => x1 + (Number(l[2]) - 1) * dx);
  const [from, to] = range ? range.map(Number) : [0, Infinity];
  return frames.filter((t) => t >= from! && t <= to!).length;
}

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
      await page.getByLabel("Speaker").selectOption({ label: "Child" });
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
    const { page } = await open(browser, site.url);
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

    const left = await arbitraryFormants(file, change ? null : range);
    let worst = { id: "", difference: 0, ours: "", praat: "" };
    let compared = 0;
    const undefinedIn = (s: string) => s === "--undefined--" || s === "undefined";
    for (const [id, name] of Object.entries(NAMES)) {
      if (left && /^[fb]\d/.test(id)) continue;
      const praat = lines.find((l) => l.startsWith(`${name}\t`))!.split("\t")[1]!;
      compared++;
      if (undefinedIn(praat)) {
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
    console.log(`${file}${range ? ` ${range.join("-")} s` : ""}: largest difference ${worst.difference.toExponential(1)} (${worst.id}: ${worst.ours}, Praat ${worst.praat}) of ${compared} full-precision values${left ? `; formants left out: ${left} frames are arbitrary in Praat` : ""}`);
  }, 40_000);
}
