// The real engine in a browser, on the session that the lab's tools wrote (parity/trials/session).
import { afterAll, beforeAll, expect, test } from "bun:test";
import { join } from "node:path";
import { enginePage } from "./engine-harness";

const session = join(import.meta.dir, "../../../parity/trials/session");
let site: Awaited<ReturnType<typeof enginePage>>;
beforeAll(async () => {
  site = await enginePage({ lab: session, sounds: join(import.meta.dir, "../../../parity/audio") });
}, 60_000);
afterAll(() => site?.close());

test("opens, analyses, reviews and saves", async () => {
  const result = await site.page.evaluate(async () => {
    const engine = createTrialsEngine(3);
    const info = await engine.open(await serverFolder("/lab"));
    let sketches = 0;
    engine.onSketches((s) => (sketches += s.length));
    await new Promise<void>((done) => engine.onProgress((p) => p.analysed === p.total && done()));
    const review = await engine.review(info.settings);
    const view = await engine.view(1, info.settings);
    const changed = { ...info.settings, trials: { ...info.settings.trials, 1: { onset: 0.3, offset: 0.4 } } };
    const newer = Promise.allSettled([engine.preview(1, info.settings), engine.preview(1, info.settings), engine.preview(1, changed)]);
    const previews = (await newer).map((p) => (p.status === "fulfilled" ? p.value.measurement.onset : (p.reason as Error).name));
    const orders = await engine.orders(2, info.settings);
    const suggestion = await engine.suggestOrder(info.vowels[0]!.vowel, info.settings);
    const spectrogram = await engine.spectrogram(3);
    const saved = await engine.export(info.settings, []);
    const zip = await engine.exportZip(info.settings, []);
    const conditions = await engine.conditions();
    const planted = await engine.planted();
    engine.close();
    return {
      info, review, sketches, previews, conditions, planted,
      view: { ...view, tracks: { ...view.tracks, f1: [...view.tracks.f1] }, amplitude: view.amplitude.values.length },
      orders: [orders.orders.length, orders.axis.nx, orders.f1.length],
      examples: suggestion.examples.length,
      spectrogram: spectrogram.db.length / spectrogram.time.nx,
      saved: saved.map((f) => [f.path, f.bytes.length] as const),
      csv: new TextDecoder().decode(saved.find((f) => f.path === "trials.csv")!.bytes),
      zip: zip.length,
    };
  });
  expect(site.problems).toEqual([]);
  expect(result.info.trials.map((t) => t.word).slice(0, 3)).toEqual(["bed", "dad", "heed"]);
  expect(result.info.vowels.map((v) => v.vowel)).toEqual(["EH", "AE", "IY"]);
  expect(result.info.settings.trials[9]?.bad).toBe(true);
  expect(result.review.measurements.length).toBe(10);
  // As the lab's check_dataVals lists them.
  expect(result.review.checks).toEqual({ bad: 1, short: 2, jumpF1: 3, jumpF2: 1 });
  expect(result.sketches).toBe(10);
  expect(result.previews).toEqual([expect.any(Number), "CancelledError", 0.3]);
  expect(result.orders[2]).toBe(result.orders[0]! * result.orders[1]!);
  expect(result.saved.length).toBe(15);
  expect(result.csv.split("\n").length).toBe(12);
  expect(result.conditions.condition[9]).toBe("hold");
  expect(result.planted).toBeNull();
}, 60_000);

test("opens a folder of sound files, silent ones included, and marks nothing by itself", async () => {
  const result = await site.page.evaluate(async () => {
    const engine = createTrialsEngine(2);
    const info = await engine.open(await serverFolder("/sounds"));
    const { settings, log } = await engine.recommended(info.settings);
    const review = await engine.review(settings);
    const silent = info.trials.find((t) => t.problem);
    const failure = await engine.view(silent!.trial, settings).catch((e: Error) => e.message);
    const files = await engine.export(settings, log);
    engine.close();
    return { info, settings, review, failure, files: files.map((f) => f.path) };
  });
  expect(site.problems).toEqual([]);
  expect(result.info.trials.length).toBe(11);
  expect(result.info.trials.filter((t) => t.problem).map((t) => t.problem)).toEqual(["The recording is silent."]);
  expect(result.failure).toBe("This trial has no usable recording.");
  expect(Object.values(result.settings.trials).some((t) => t.bad)).toBe(false);
  expect(result.review.measurements.filter(Boolean).length).toBe(10);
  expect(result.files.length).toBe(16);
}, 60_000);
