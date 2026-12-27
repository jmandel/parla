// The real engine in a real worker. Needs web/scripts/build-wasm.sh to have run.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { Client } from "./client";
import { type DefaultSettings, type Measurements, type Settings, SupersededError } from "./types";

const engine = new Client();
const file = (name: string) => Bun.file(new URL(`../../../parity/${name}`, import.meta.url)).arrayBuffer();
let standard: DefaultSettings;
let settings: Settings;

beforeAll(async () => {
  standard = await engine.defaults();
  settings = { ...standard, pitch: standard.pitch.filteredAc };
});
afterAll(() => engine.terminate());

const reason = (p: Promise<unknown>) => p.then(() => "no error", (e: Error) => e.message);

test("defaults come from Rust in the shape of types.ts", () => {
  expect(standard.pitch.rawCc).toMatchObject({ method: "rawCc", timeStep: null, floor: 75, ceiling: 600 });
  expect(standard.formant.ceiling).toBe(5500);
  expect(["straight", "exponentialDecay"]).toContain(standard.cpps.trend);
});

test("opens a recording and gives its samples and peaks", async () => {
  const bytes = await file("audio/stereo_offset.wav");
  const info = await engine.open(bytes);
  expect(info).toMatchObject({ sampleRate: 32000, channels: 2 });
  expect(info.duration).toBeCloseTo(0.8, 9);
  expect(bytes.byteLength).toBe(0); // transferred
  const [left, right] = await engine.samples(info.id, 0, info.duration);
  expect([left!.length, right!.length]).toEqual([25600, 25600]);
  const peaks = await engine.peaks(info.id, 1, 0, info.duration, 1);
  expect(peaks[0]).toBeCloseTo(right!.reduce((a, b) => Math.min(a, b)), 6);
  expect(peaks[1]).toBeCloseTo(right!.reduce((a, b) => Math.max(a, b)), 6);
  await engine.close(info.id);
  expect(await reason(engine.pitch(info.id, settings.pitch))).toBe("This recording is not open.");
});

test("opens compressed files with the decoders, also again in the analysis worker", async () => {
  const wav = await engine.open(await file("formats/s16le.wav"));
  const flac = await engine.open(await file("formats/s16.flac"));
  expect(await engine.samples(flac.id, 0, 1)).toEqual(await engine.samples(wav.id, 0, 1));
  const mp3 = await engine.open(await file("formats/speech.mp3"));
  expect(mp3).toMatchObject({ sampleRate: 16000, channels: 1, duration: 8591 / 16000 });
  expect((await engine.intensity(mp3.id, settings.intensity)).db.length).toBeGreaterThan(10);
});

test("errors are sentences for the user", async () => {
  expect(await reason(engine.open(new TextEncoder().encode("not audio").buffer as ArrayBuffer))).toMatch(/cannot be opened|can be opened/);
  const short = await engine.openSamples([new Float32Array(10)], 16000);
  expect(await reason(engine.pitch(short.id, settings.pitch))).toMatch(/too short/);
});

test("draws pitch with NaN where there is no voice", async () => {
  const { id } = await engine.open(await file("audio/sentence_female.wav"));
  const { axis, hz, strength } = await engine.pitch(id, settings.pitch);
  expect([hz.length, strength.length]).toEqual([axis.nx, axis.nx]);
  const voiced = hz.filter((f) => !Number.isNaN(f));
  expect(voiced.length).toBeGreaterThan(20);
  expect(voiced.length).toBeLessThan(hz.length);
});

test("tiles of the spectrogram join to the whole", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_female.wav"));
  const narrow = { ...standard.spectrogram, windowLength: 0.03, timeStep: 0.0071, maxFrequency: 3000 };
  for (const s of [standard.spectrogram, narrow, { ...narrow, windowShape: "hanning" as const }]) {
    const whole = await engine.spectrogram(id, s, 0, duration);
    expect(whole.db.length).toBe(whole.time.nx * whole.frequency.nx);
    const edges = [0, 0.0001, 0.3, 0.3 + 1e-6, whole.time.x1 + 100 * whole.time.dx, 1.1, duration].sort((a, b) => a - b);
    const joined: number[] = [];
    for (let i = 1; i < edges.length; i++) {
      const tile = await engine.spectrogram(id, s, edges[i - 1]!, edges[i]!);
      expect(tile.frequency).toEqual(whole.frequency);
      if (tile.time.nx) expect(tile.time.x1).toBe(whole.time.x1 + (joined.length / whole.frequency.nx) * whole.time.dx);
      joined.push(...tile.db);
    }
    expect(joined).toEqual([...whole.db]);
  }
});

test("a pool of any size gives the same spectrogram", async () => {
  const bytes = await file("audio/sentence_male.wav");
  const results: number[][] = [];
  for (const size of [1, 5]) {
    const other = new Client(size);
    const { id, duration } = await other.open(bytes.slice(0));
    const fine = { ...standard.spectrogram, windowLength: 0.03, timeStep: 0.0005 };
    // The second time, the ranges have other lengths, because the speed is known.
    for (let i = 0; i < 2; i++) results.push([...(await other.spectrogram(id, fine, 0, duration)).db]);
    other.terminate();
  }
  for (const other of results.slice(1)) expect(other).toEqual(results[0]!);
});

test("draws formants and intensity", async () => {
  const { id } = await engine.open(await file("audio/sentence_female.wav"));
  const f = await engine.formants(id, settings.formant);
  expect(f.hz.length).toBe(f.axis.nx * f.perFrame);
  expect(f.bandwidth.length).toBe(f.hz.length);
  expect(f.intensity.length).toBe(f.axis.nx);
  const i = await engine.intensity(id, settings.intensity);
  expect(i.db.length).toBe(i.axis.nx);
});

test("tracked formants are what is drawn and what is measured", async () => {
  const { id, duration } = await engine.open(await file("audio/voice_low.wav"));
  expect(standard.formant.tracking).toBe(null);
  const tracking = { ...standard.tracking, tracks: 2 };
  const tracked = { ...settings, formant: { ...settings.formant, tracking } };
  const drawn = await engine.formants(id, tracked.formant);
  expect(drawn.perFrame).toBe(2);
  expect([...drawn.hz].every(Number.isFinite)).toBe(true);
  const { formants } = await engine.measure(id, tracked, 0, duration);
  expect(formants[1]!.frequency).toBeGreaterThan(formants[0]!.frequency!);
  expect(formants[2]!.frequency).toBe(null);
  // Other references do not need the analysis again; more tracks than there are formants are refused with the reason.
  const higher = { ...tracking, references: [1500, 2500, 3500, 4500, 5500], frequencyCost: 10 };
  expect((await engine.formants(id, { ...settings.formant, tracking: higher })).hz[0]).toBeGreaterThan(1000);
  const many = { ...settings, formant: { ...settings.formant, tracking: { ...tracking, tracks: 5 } } };
  expect(await reason(engine.formants(id, many.formant))).toMatch(/5 formants cannot be tracked/);
  expect((await engine.measure(id, many, 0, duration)).problems.formants).toMatch(/5 formants cannot be tracked/);
});

test("long-term average spectrum of a range", async () => {
  const { id } = await engine.open(await file("audio/voice_low.wav"));
  const { axis, db } = await engine.ltas(id, standard.ltasBandwidth, 0.2, 0.7);
  expect(axis).toMatchObject({ xmin: 0, xmax: 22050, nx: 221, dx: 100, x1: 50 });
  expect(db.length).toBe(221);
  expect([...db].every(Number.isFinite)).toBe(true);
  expect(await reason(engine.ltas(id, 0.1, 0.2, 0.7))).toMatch(/bandwidth should be greater/);
  expect(await reason(engine.ltas(id, 100, 5, 6))).toBe("There are no samples in this range.");
});

/** Lines of parity/expected: a keyword and numbers. */
const praat = async (area: string, name: string) =>
  new TextDecoder()
    .decode(await file(`expected/${area}/${name}.txt`))
    .trimEnd()
    .split("\n")
    .map((line) => line.split("\t"))
    .map(([key, ...values]) => ({ key, values: values.map(Number) }));

test("tracked formants and long-term average spectra are those of Praat", async () => {
  let compared = 0;
  const close = (ours: number | null, praat: number, tolerance: number) => {
    compared++;
    if (ours === null || !(Math.abs(ours - praat) <= tolerance)) throw new Error(`${ours}, but Praat has ${praat}`);
  };
  // Without digital silence, where Praat's result depends on rounding errors (docs/SPEC.md).
  for (const name of ["voice_low", "voice_creaky", "sentence_female", "stereo_offset"]) {
    const { id } = await engine.open(await file(`audio/${name}.wav`));
    for (const { values } of await praat("ltas_range", name)) {
      const [bandwidth, from, to, xmax, x1, ...levels] = values;
      const { axis, db } = await engine.ltas(id, bandwidth!, from!, to!);
      expect(axis).toMatchObject({ xmin: 0, xmax: xmax!, nx: levels.length, dx: bandwidth!, x1: x1! });
      levels.forEach((level, i) => close(db[i]!, level, 1e-6));
    }

    const lines = await praat("tracking", name);
    const first = lines.slice(1, lines.findIndex((line) => line.key === "set" && line.values[0] === 2));
    const formant = { ...settings.formant, tracking: standard.tracking };
    const { hz, bandwidth, perFrame, axis } = await engine.formants(id, formant);
    const frames = first.filter((line) => line.key === "frame");
    expect([axis.nx, perFrame]).toEqual([frames.length, 3]);
    frames.flatMap((line) => line.values).forEach((praat, i) => {
      close((i % 2 ? bandwidth : hz)[i >> 1]!, praat, (i % 2 ? 1e-5 : 1e-6) * praat);
    });
    const range = first.findIndex((line) => line.key === "range");
    const [from, to] = first[range]!.values;
    const measured = await engine.measure(id, { ...settings, formant }, from!, to!);
    for (let n = 0; n < 3; n++) {
      const [mean, median] = first[range + 1 + n]!.values;
      close(measured.formants[n]!.frequency, mean!, 1e-6 * mean!);
      close(measured.formants[n]!.median, median!, 1e-6 * median!);
    }
  }
  expect(compared).toBeGreaterThan(9000);
});

test("measures a range, a cursor and an impossible recording", async () => {
  const { id, duration } = await engine.open(await file("audio/voice_low.wav"));
  const range = await engine.measure(id, settings, 0, duration);
  expect(range.problems).toEqual({});
  expect(range.formants).toHaveLength(5);
  expect(range.pitch.hertz.mean).toBeGreaterThan(50);
  expect(range.voice!.jitterLocal).toBeGreaterThan(0);
  expect(range.cpps).toBeGreaterThan(0);
  expect(range.pending).toEqual([]);
  expect(range.harmonicity).toBeGreaterThan(0);
  const cursor = await engine.measure(id, settings, duration / 2, duration / 2);
  expect(cursor.pitch.hertz.mean).toBeGreaterThan(50);
  expect(cursor.pitch.hertz.median).toBeNull();
  expect(cursor.voice).toBeNull();
  const short = await engine.openSamples([new Float32Array(10)], 16000);
  const nothing = await engine.measure(short.id, settings, 0, 1);
  expect(nothing.pitch.hertz.mean).toBeNull();
  expect(nothing.problems.pitch).toMatch(/too short/);
});

test("the quick measurements come early, and drawing does not wait for the slow ones", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const order: string[] = [];
  let early: Measurements | undefined;
  const done = engine.measure(id, settings, 0, duration, "main", (m) => {
    early ??= m;
    order.push(m.pending.join());
  });
  done.then(() => order.push("done"));
  while (!early) await engine.peaks(id, 0, 0, 1, 10);
  await engine.peaks(id, 0, 0, 1, 10);
  order.push("drawn");
  const m = await done;
  expect(early.pending).toContain("cpps");
  expect(order.at(-1)).toBe("done");
  expect(order.indexOf("drawn")).toBeGreaterThan(0);
  const missing = Object.fromEntries(early.pending.map((q) => [q, null]));
  expect(early).toEqual({ ...m, ...missing, pending: early.pending });
  // Nothing is computed twice.
  let again = false;
  expect(await engine.measure(id, settings, 0, duration, "main", () => (again = true))).toEqual(m);
  expect(again).toBe(false);
});

test("drawing never waits for an analysis", async () => {
  // A minute of a buzz with a changing pitch.
  const rate = 44100;
  const samples = Float32Array.from({ length: 60 * rate }, (_, i) => 0.4 * Math.sin((750 * i) / rate + 20 * Math.sin(i / rate)) ** 7);
  const { id } = await engine.openSamples([samples], rate);
  let running = true;
  const analyses = Promise.all([engine.pitch(id, settings.pitch), engine.formants(id, settings.formant)]).then(() => (running = false));
  const times: number[] = [];
  for (let from = 0; running; from = (from + 2) % 58) {
    const start = performance.now();
    await engine.spectrogram(id, standard.spectrogram, from, from + 2);
    await engine.peaks(id, 0, from, from + 2, 1000);
    await engine.samples(id, from, from + 0.1);
    times.push(performance.now() - start);
  }
  await analyses;
  console.log(`a minute at 44.1 kHz: ${times.length} drawings during the analyses, the slowest ${Math.max(...times).toFixed(0)} ms`);
  expect(times.length).toBeGreaterThan(5);
  expect(Math.max(...times)).toBeLessThan(200);
  await engine.close(id);
}, 30_000);

test("a newer measurement replaces older ones", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const ends = [duration, 0.5, 0.6, 0.7];
  const other = engine.measure(id, settings, 0.3, 0.8, "batch");
  const results = await Promise.allSettled(ends.map((to) => engine.measure(id, settings, 0, to)));
  expect(results.slice(1, 3).every((r) => r.status === "rejected" && r.reason instanceof SupersededError)).toBe(true);
  expect((results[3] as PromiseFulfilledResult<Measurements>).value.to).toBe(0.7);
  expect((await other).cpps).not.toBeNull();
});

test("spectrum of a selection has moments", async () => {
  const { id } = await engine.open(await file("audio/voice_low.wav"));
  const { axis, db, moments } = await engine.spectrum(id, 0.1, 0.2);
  expect(db.length).toBe(axis.nx);
  expect(moments!.centreOfGravity).toBeGreaterThan(0);
});

test("resynthesis, points and WAV", async () => {
  const { id, duration } = await engine.open(await file("audio/voice_low.wav"));
  const points = await engine.pitchPoints(id, settings.pitch, null);
  const fewer = await engine.pitchPoints(id, settings.pitch, 2);
  expect(fewer.length).toBeLessThan(points.length);
  expect(await engine.simplifyPoints(points, 2)).toEqual(fewer);
  const higher = points.map((p) => ({ ...p, value: p.value * 1.5 }));
  const result = await engine.resynthesise(id, settings.pitch, higher, [{ time: 0, value: 2 }]);
  expect(result.duration).toBeCloseTo(2 * duration, 1);
  const { bytes, clipped } = await engine.encodeWav(result.id, 0, result.duration);
  expect(clipped).toBeGreaterThanOrEqual(0);
  const again = await engine.open(bytes.buffer as ArrayBuffer);
  expect(again.duration).toBeCloseTo(result.duration, 3);
});

test("TextGrids go both ways", async () => {
  const text = await engine.writeTextGrid(await engine.parseTextGrid(await file("textgrids/mixed_utf16.TextGrid")));
  expect(text).toBe(new TextDecoder().decode(await file("textgrids/mixed.TextGrid")));
});

test("a newer request replaces a waiting one of the same view only", async () => {
  const { id } = await engine.open(await file("audio/voice_low.wav"));
  const calls = [0.1, 0.2, 0.3].map((to) => engine.peaks(id, 0, 0, to, 10));
  const other = engine.peaks(id, 0, 0, 1, 10, "overview");
  const results = await Promise.allSettled(calls);
  expect(results.map((r) => r.status)).toEqual(["rejected", "rejected", "fulfilled"]);
  expect((results[1] as PromiseRejectedResult).reason).toBeInstanceOf(SupersededError);
  expect((await other).length).toBe(20);
});

test("after a crash every recording is there again", async () => {
  const wav = await engine.open(await file("audio/voice_low.wav"));
  const microphone = await engine.openSamples([Float32Array.from({ length: 8000 }, (_, i) => Math.sin(i / 10) / 2)], 16000);
  const points = await engine.pitchPoints(wav.id, settings.pitch, null);
  const higher = points.map((p) => ({ ...p, value: p.value * 1.5 }));
  const changed = await engine.resynthesise(wav.id, settings.pitch, higher, []);
  const ids = [wav.id, microphone.id, changed.id];
  const all = () => Promise.all(ids.map((id) => engine.samples(id, 0, 1)));
  const before = await all();
  // Bun compares NaN only in plain arrays.
  const pitch = async () => [...(await engine.pitch(changed.id, settings.pitch)).hz];
  const pitchBefore = await pitch();
  await engine.close(wav.id); // the changed one stays all the same
  ids.shift();

  const crashes = engine.panic().map(reason);
  const waiting = engine.samples(microphone.id, 0, 1);
  for (const crash of crashes) expect(await crash).toMatch(/The analysis stopped/);
  expect(await waiting).toEqual(before[1]!);
  expect(await all()).toEqual(before.slice(1));
  expect(await pitch()).toEqual(pitchBefore);
  expect(await reason(engine.samples(wav.id, 0, 1))).toBe("This recording is not open.");
});
