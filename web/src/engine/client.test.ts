// The real engine in a real worker. Needs web/scripts/build-wasm.sh to have run.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { Client } from "./client";
import { type DefaultSettings, type EditStep, type FormantGrid, type IntervalTier, type Measurements, type Settings, SupersededError, type TextGrid } from "./types";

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
  const f1 = range.formants[0]!;
  expect(f1.minimum!).toBeLessThan(f1.median!);
  expect(f1.maximum!).toBeGreaterThan(f1.median!);
  expect(f1.timeOfMinimum!).toBeWithin(0, duration);
  expect(f1.timeOfMaximum!).toBeWithin(0, duration);
  expect(Number.isFinite(f1.slope)).toBe(true);
  expect(range.formantCount!.minimum).toBeLessThanOrEqual(range.formantCount!.maximum);
  expect(range.pitch.hertz.mean).toBeGreaterThan(50);
  expect(range.voice!.jitterLocal).toBeGreaterThan(0);
  expect(range.cpps).toBeGreaterThan(0);
  expect(range.pending).toEqual([]);
  expect(range.harmonicity).toBeGreaterThan(0);
  const cursor = await engine.measure(id, settings, duration / 2, duration / 2);
  expect(cursor.pitch.hertz.mean).toBeGreaterThan(50);
  expect(cursor.pitch.hertz.median).toBeNull();
  expect(cursor.voice).toBeNull();
  expect(cursor.formantCount).toBeNull();
  expect(cursor.formants[0]!.slope).toBeNull();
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

test("vowels of intervals, their means and ellipses, and scales", async () => {
  const { id } = await engine.open(await file("audio/sentence_male.wav"));
  const intervals = [
    { start: 0.4, end: 0.6 },
    { start: 1, end: 1.2 },
    { start: 2, end: 2 },
  ];
  const vowels = await engine.vowels(id, settings.formant, intervals, "middleHalf");
  expect(vowels.map((v) => v.start)).toEqual([0.4, 1, 2]);
  expect(vowels[0]!.duration).toBeCloseTo(0.2, 12);
  const measured = await engine.measure(id, settings, 0.45, 0.55);
  expect(vowels[0]!.formants).toEqual(measured.formants.slice(0, 4).map((f) => f.median));
  expect(vowels[2]!.formants).toEqual([null, null, null, null]);

  const marks = [
    { label: "a", f1: 700, f2: 1300 },
    { label: "a", f1: 750, f2: 1200 },
    { label: "a", f1: 800, f2: 1350 },
    { label: "i", f1: 300, f2: 2300 },
  ];
  const [a, i] = await engine.summariseVowels(marks, "bark", { sigmas: 2 });
  const [x, y] = await engine.toScale(Float64Array.of(a!.f2, a!.f1), "bark");
  expect(a).toMatchObject({ label: "a", count: 3, f1: expect.any(Number), covariance: { xx: expect.any(Number) } });
  expect(a!.mean.x).toBeCloseTo(x!, 9);
  expect(a!.mean.y).toBeCloseTo(y!, 9);
  expect(a!.ellipse).toHaveLength(202);
  expect(i).toMatchObject({ count: 1, covariance: null, ellipse: null });
  const [f] = await engine.fromScale(Float64Array.of(x!), "bark");
  expect(f).toBeCloseTo(a!.f2, 9);
});

test("vowels sound at once, also while an analysis runs", async () => {
  const path = [
    { time: 0, f1: 700, f2: 1300 },
    { time: 0.5, f1: 300, f2: 2300 },
  ];
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const analysis = engine.measure(id, settings, 0, duration);
  const times: number[] = [];
  for (let i = 0; i < 5; i++) {
    const start = performance.now();
    const { samples, sampleRate } = await engine.vowelSound(standard.vowelSound, path, 0.2);
    times.push(performance.now() - start);
    expect(samples.length / sampleRate).toBeCloseTo(0.5, 3);
  }
  console.log(`a vowel of 0.5 s after ${times.map((t) => t.toFixed(0)).join(", ")} ms`);
  expect(Math.max(...times)).toBeLessThan(50);
  await analysis;

  const recording = await engine.vowelRecording(standard.vowelSound, path, 0.2);
  expect(recording).toMatchObject({ sampleRate: 44100, channels: 1, duration: 0.5 });
  const { formants } = await engine.measure(recording.id, settings, 0, 0.03);
  expect(formants[0]!.median).toBeWithin(600, 750);
  const back = await engine.changeVowelPath(path, "reverse");
  expect(back.map((p) => p.f1)).toEqual([300, 700]);
  const longer = await engine.changeVowelPath(path, { extend: { f1: 5000, f2: 1000, seconds: 0.1 } });
  expect(longer.at(-1)).toMatchObject({ f1: standard.vowelLimits.f1Maximum, f2: 1000 });
  expect((await engine.changeVowelPath(path, { duration: 1 })).at(-1)!.time).toBe(1);
  expect(await reason(engine.vowelSound(standard.vowelSound, [], 0.2))).toMatch(/Choose a place/);
});

test("a formant grid has the points of the analysis", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const grid = await engine.formantGrid(id, settings.formant);
  const { axis, hz, perFrame } = await engine.formants(id, settings.formant);
  expect(grid).toMatchObject({ xmin: 0, xmax: duration });
  const f1 = [...hz].filter((f, i) => i % perFrame === 0 && !Number.isNaN(f));
  expect(grid.formants[0]!.frequency.map((p) => p.value)).toEqual(f1);
  expect(grid.formants[0]!.frequency[0]!.time).toBeGreaterThanOrEqual(axis.x1);

  const raised = await engine.shiftFormant(grid, 0, { factor: 1.33 }, 1, 1.2);
  const near = ({ formants }: FormantGrid) => formants[0]!.frequency.find((p) => p.time > 1.1)!.value;
  expect(near(raised)).toBeCloseTo(1.33 * near(grid), 6);
  expect(raised.formants[1]).toEqual(grid.formants[1]!);
  const changed = await engine.changeFormants(id, grid, raised);
  expect(changed).toMatchObject({ sampleRate: 44100, channels: 1, duration });
  const moved = await engine.movedFormants(id, changed.id, raised, settings.formant, 1, 1.2);
  expect(moved).toHaveLength(3);
  expect(moved[0]!.asked! / moved[0]!.before!).toBeCloseTo(1.33, 2);
  // It is what `measure` finds in the new recording, without the 25 ms at the ends.
  const inside = await engine.measure(changed.id, settings, 1.025, 1.175);
  expect(moved[0]!.measured!).toBeCloseTo(inside.formants[0]!.median!, 6);
  expect(Math.abs(moved[1]!.measured! / moved[1]!.before! - 1)).toBeLessThan(0.1);
  const [before, after] = await Promise.all([id, changed.id].map((i) => engine.samples(i, 0, duration)));
  const difference = (from: number, to: number) => {
    const part = (s: Float32Array[]) => s[0]!.slice(from * 44100, to * 44100);
    return part(before!).reduce((most, x, i) => Math.max(most, Math.abs(x - part(after!)[i]!)), 0);
  };
  expect(difference(0, 0.95)).toBe(0);
  expect(difference(1, 1.2)).toBeGreaterThan(0.01);
  // The resonances have died out.
  expect(difference(1.5, 4)).toBeLessThan(1e-6);
});

test("a ceiling for each frame, how well each fits a range, and a person's choice", async () => {
  const { id } = await engine.open(await file("audio/sentence_female.wav"));
  const automatic = { ...settings.formant, automaticCeiling: standard.automaticCeiling };
  expect((await engine.formants(id, settings.formant)).ceiling).toBeNull();
  const found = await engine.formants(id, automatic);
  expect(found.ceiling!.length).toBe(found.axis.nx);
  expect(new Set(found.ceiling!).size).toBeGreaterThan(1);

  const fits = await engine.ceilings(id, automatic, 0.6, 0.9);
  expect(fits.ceilings.length).toBe(9);
  expect(fits.ceilings[4]).toBe(settings.formant.ceiling);
  expect(fits.stresses[fits.best!]).toBe(Math.min(...fits.stresses.map((s) => s ?? Infinity)));
  // Without an automatic ceiling, those around the fixed one.
  const around = await engine.ceilings(id, settings.formant, 0.6, 0.9);
  expect(around).toEqual({ ...fits, current: 4 });

  const choices = [{ from: 0.6, to: 0.9, candidate: 0 }];
  const chosen = { ...automatic, automaticCeiling: { ...automatic.automaticCeiling, choices } };
  expect((await engine.ceilings(id, chosen, 0.6, 0.9)).current).toBe(0);
  const { axis, ceiling } = await engine.formants(id, chosen);
  const expected = found.ceiling!.map((c, i) => {
    const time = axis.x1 + i * axis.dx;
    return time >= 0.6 && time < 0.9 ? fits.ceilings[0]! : c;
  });
  expect([...ceiling!]).toEqual([...expected]);

  // Without a path finder nothing changes outside the chosen range, and in it are the formants with that ceiling.
  const corrected = { ...chosen, automaticCeiling: { ...chosen.automaticCeiling, finder: null } };
  const fixed = await engine.formants(id, settings.formant);
  const other = await engine.formants(id, { ...settings.formant, ceiling: fits.ceilings[0]! });
  const mixed = await engine.formants(id, corrected);
  expect(mixed.axis).toEqual(fixed.axis);
  const f1 = ({ hz, perFrame }: typeof fixed, i: number) => hz[i * perFrame]!;
  for (let i = 0; i < fixed.axis.nx; i++) {
    const time = fixed.axis.x1 + i * fixed.axis.dx;
    expect(f1(mixed, i)).toBe(f1(time >= 0.6 && time < 0.9 ? other : fixed, i));
  }
  expect((await engine.ceilings(id, corrected, 0.6, 0.9)).current).toBe(0);

  const tooHigh = { ...automatic, ceiling: 21000 };
  expect(await reason(engine.formants(id, tooHigh))).toMatch(/highest ceiling would be/);
});

test("the voice source is a new recording without the formants", async () => {
  const { id, duration } = await engine.open(await file("audio/voice_low.wav"));
  const source = await engine.voiceSource(id, standard.lpc);
  expect(source.sampleRate).toBeCloseTo(11000, 6);
  expect(source.duration).toBeCloseTo(duration, 6);
  // The resonances were wide peaks; in the source, F1 of 0.5 to 0.7 s is no longer one.
  const level = async (id: number, from: number, to: number) => {
    const { axis, db } = await engine.spectrum(id, 0.5, 0.7);
    return Math.max(...db.filter((_, i) => axis.x1 + i * axis.dx >= from && axis.x1 + i * axis.dx < to));
  };
  const f1 = (await engine.measure(id, settings, 0.5, 0.7)).formants[0]!.median!;
  const drop = async (id: number) => (await level(id, f1 - 80, f1 + 80)) - (await level(id, f1 + 300, f1 + 500));
  expect(await drop(source.id)).toBeLessThan((await drop(id)) - 5);
});

test("one frame of linear prediction: spectrum, resonances and vocal tract", async () => {
  const { id } = await engine.open(await file("audio/voice_low.wav"));
  const { time, spectrum, formants, tract } = await engine.vocalTract(id, standard.lpc, 0.6);
  expect(Math.abs(time - 0.6)).toBeLessThanOrEqual(standard.lpc.timeStep / 2 + 1e-9);
  expect(spectrum.db.length).toBe(spectrum.axis.nx);
  expect(spectrum.axis.xmax).toBeCloseTo(5500, 6);
  expect(tract.area.length).toBe(standard.lpc.order);
  expect(tract.axis.xmax).toBeCloseTo(0.17, 9);
  expect(Math.min(...tract.area)).toBeGreaterThan(0);
  // The first resonance is that of the formant analysis, and the spectrum is higher there than beside it.
  const f1 = formants[0]!.frequency;
  const measured = (await engine.measure(id, settings, time, time)).formants[0]!.frequency!;
  expect(Math.abs(f1 / measured - 1)).toBeLessThan(0.1);
  const at = (hz: number) => spectrum.db[Math.round((hz - spectrum.axis.x1) / spectrum.axis.dx)]!;
  expect(at(f1)).toBeGreaterThan(at(f1 + 300));
});

test("pauses and speech cover the recording, and another threshold is quick", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const covers = (intervals: { start: number; end: number }[]) => {
    expect([intervals[0]!.start, intervals.at(-1)!.end]).toEqual([0, duration]);
    for (let i = 1; i < intervals.length; i++) expect(intervals[i]!.start).toBe(intervals[i - 1]!.end);
  };
  const { intervals, loudnessRange } = await engine.silences(id, { ...standard.silences, silentLabel: "pause", soundingLabel: "" });
  covers(intervals);
  expect(new Set(intervals.map((i) => i.text))).toEqual(new Set(["pause", ""]));
  expect(loudnessRange!).toBeGreaterThan(25);
  const start = performance.now();
  const more = (await engine.silences(id, { ...standard.silences, threshold: -10 })).intervals;
  expect(performance.now() - start).toBeLessThan(50);
  expect(more.length).not.toBe(intervals.length);
  const speech = await engine.speechActivity(id, standard.speechActivity);
  covers(speech.intervals);
  expect(speech.intervals.some((i) => i.text === "speech")).toBe(true);
  expect(await reason(engine.silences(id, { ...standard.silences, threshold: 5 }))).toMatch(/negative/);
});

test("more measurements: only what was asked for, with reasons for what is missing", async () => {
  const { id } = await engine.open(await file("audio/voice_low.wav"));
  const m = await engine.measureMore(id, standard.more, 0.2, 0.8, ["spectrum", "ltas", "gne"]);
  expect(m.problems).toEqual({});
  expect(m.spectrum!.densityDifference!).toBeLessThan(0);
  expect(m.ltas!.slope!).toBeLessThan(0);
  expect(m.ltas!.trend!.slope).toBeLessThan(0);
  expect(m.gne!).toBeGreaterThan(0.9);
  expect(await engine.measureMore(id, standard.more, 0.2, 0.8, ["gne"])).toMatchObject({ spectrum: null, ltas: null, gne: m.gne });
  const wrong = { ...standard.more, gne: { ...standard.more.gne, step: 1 } };
  const some = await engine.measureMore(id, wrong, -1, 0.8, ["spectrum", "gne"]);
  expect([some.from, some.gne]).toEqual([0, null]);
  expect(some.spectrum).not.toBeNull();
  expect(some.problems.gne).toMatch(/100 bands/);
  const none = await engine.measureMore(id, standard.more, 0.2, 0.2, ["spectrum"]);
  expect(none.spectrum).toBeNull();
  expect(none.problems.spectrum).toMatch(/no samples/);

  const peak = (await engine.nearestPeak(id, 0.2, 0.8, 500))!;
  expect(Math.abs(peak.frequency - 500)).toBeLessThan(100);
  const { axis, db } = await engine.voicedLtas(id, standard.more.voicedLtas, 0.2, 0.8);
  expect([axis.nx, axis.dx, db.length]).toEqual([50, 100, 50]);
  const voiced = { ...standard.more, ltas: { ...standard.more.ltas, voiced: true } };
  const line = await engine.trendLine(id, standard.trendLine, voiced, 0.2, 0.8);
  expect(line.axis).toEqual(axis);
  expect(line.db[1]! - line.db[0]!).toBeCloseTo(line.db[49]! - line.db[48]!, 9);
  expect((await engine.harmonicLtas(id, standard.more.voicedLtas, 0.2, 0.8)).db.length).toBe(20);
});

test("auditory spectrograms join like the spectrogram, and MFCC", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_female.wav"));
  for (const settings of Object.values(standard.auditory)) {
    const all = await engine.auditorySpectrogram(id, settings, 0, duration);
    const { nx } = all.bands;
    expect(all.values.length).toBe(all.time.nx * nx);
    expect(all.hertz.length).toBe(nx);
    expect(all.values.every(Number.isFinite)).toBe(true);
    expect(all.values.reduce((a, b) => Math.max(a, b))).toBeCloseTo(all.maximum, 3);
    const parts = await Promise.all([0, 1, 2].map((i) =>
      engine.auditorySpectrogram(id, settings, (i * duration) / 3, ((i + 1) * duration) / 3, `part ${i}`)));
    expect(parts.reduce((n, p) => n + p.time.nx, 0)).toBe(all.time.nx);
    expect(parts[1]!.values).toEqual(all.values.slice(parts[0]!.values.length, parts[0]!.values.length + parts[1]!.values.length));
  }
  const { axis, coefficients, values } = await engine.mfcc(id, standard.mfcc);
  expect(coefficients).toBe(12);
  expect(values.length).toBe(axis.nx * 13);
});

test("TextGrids go both ways", async () => {
  const text = await engine.writeTextGrid(await engine.parseTextGrid(await file("textgrids/mixed_utf16.TextGrid")));
  expect(text).toBe(new TextDecoder().decode(await file("textgrids/mixed.TextGrid")));
});

const label = (text: string, start: number, end: number) => ({ text, start, end });

test("steps on the sound, back and forth, with the annotation", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_female.wav"));
  const whole = (await engine.samples(id, 0, duration))[0]!;
  const sampleRate = whole.length / duration;
  const cut: EditStep = { kind: "cut", from: 0.5, to: 0.8 };
  const first = await engine.edit(id, [cut]);
  expect(first).toMatchObject({ channels: 1, sampleRate });
  expect(first.duration).toBeCloseTo(duration - 0.3, 3);
  expect(first.changes).toHaveLength(1);
  expect(first.changes[0]![0]).toMatchObject({ duration: 0, content: "new" });
  const after = (await engine.samples(first.id, 0, duration))[0]!;
  const at = Math.round(first.changes[0]![0]!.from * sampleRate);
  const gone = whole.length - after.length;
  expect(after).toEqual(Float32Array.from([...whole.slice(0, at), ...whole.slice(at + gone)]));

  // What was cut goes in again elsewhere: a copy of the sound before the cut.
  const sources = { clip: { steps: [], from: 0.5, to: 0.8 } };
  const paste: EditStep = { kind: "paste", from: 0, to: 0, source: "clip" };
  const second = await engine.edit(id, [cut, paste], sources);
  expect(second.duration).toBeCloseTo(duration, 4);
  expect((await engine.samples(second.id, 0, 0.29))[0]!.slice(0, 1000)).toEqual(whole.slice(at, at + 1000));
  // The earlier result is gone, and says that a newer one is there.
  expect(await engine.samples(first.id, 0, 1).catch((e) => e)).toBeInstanceOf(SupersededError);
  // The analysis is of the new sound.
  const pitch = await engine.pitch(second.id, settings.pitch);
  expect(pitch.axis.xmax).toBeCloseTo(second.duration, 9);

  // Undo, redo, and undo of everything.
  for (const steps of [[cut], [cut, paste], [], [cut]]) {
    const result = await engine.edit(id, steps, sources);
    expect(result.changes).toHaveLength(steps.length);
    const samples = (await engine.samples(result.id, 0, 9))[0]!;
    expect(samples.length).toBe(steps.length === 1 ? after.length : whole.length);
    if (steps.length === 1) expect(samples).toEqual(after);
    if (steps.length === 0) expect(samples).toEqual(whole);
  }
  // A step that cannot be done leaves the last result.
  const last = await engine.edit(id, [cut]);
  const wrong = engine.edit(id, [cut, { kind: "cut", from: 0, to: 9 }]);
  expect(await reason(wrong)).toMatch(/cut everything away/);
  expect((await engine.samples(last.id, 0, 9))[0]!).toEqual(after);
  // Neither closing the result nor the opened recording ends the other.
  await engine.close(last.id);
  const again = await engine.edit(id, [cut]);
  await engine.close(id);
  expect((await engine.samples(again.id, 0, 9))[0]!).toEqual(after);

  const intervals = [label("a", 0, 0.4), label("b", 0.4, 0.6), label("c", 0.6, 0.7), label("", 0.7, duration)];
  const grid: TextGrid = { xmin: 0, xmax: duration, tiers: [{ type: "intervals", name: "words", intervals }] };
  const followed = await engine.followEdit(grid, first.changes[0]!);
  expect(followed.lost).toEqual([{ tier: "words", ...label("c", 0.6, 0.7) }]);
  const words = (followed.grid.tiers[0] as IntervalTier).intervals.map((i) => i.text);
  expect(words).toEqual(["a", "b", ""]);
  const times = await engine.followTimes(Float64Array.of(0.2, 0.6, 1), first.changes[0]!);
  expect(times[0]).toBe(0.2);
  expect(times[1]).toBeNaN();
  expect(times[2]).toBeCloseTo(0.7, 4);
  const part = await engine.textGridPart(grid, 0.5, 0.65);
  expect(part.xmax).toBeCloseTo(0.15, 9);
  expect(part.tiers[0]).toMatchObject({ intervals: [{ text: "b", start: 0 }, { text: "c" }] });
});

test("every kind of step is understood", async () => {
  const { id, duration } = await engine.open(await file("audio/stereo_offset.wav"));
  const other = await engine.open(await file("audio/voice_low.wav"));
  const all = { from: 0, to: duration };
  const { edit } = standard;
  const { factor, floor, ceiling } = edit.lengthen;
  const rawAc = standard.pitch.rawAc;
  const kinds: EditStep[] = [
    { kind: "keep", from: 0.05, to: 0.7 },
    { kind: "insertSilence", at: 0.1, duration: 0.1 },
    { kind: "silence", from: 0.2, to: 0.25 },
    { kind: "reverse", from: 0.2, to: 0.3 },
    { kind: "fadeIn", from: 0, to: 0.01 },
    { kind: "fadeOut", from: 0.5, to: 0.6 },
    { kind: "level", from: 0.1, to: 0.2, dB: -3 },
    { kind: "multiply", ...all, factor: 0.5 },
    { kind: "filter", ...all, filter: { kind: "passBand", ...edit.passBand }, scale: "none" },
    { kind: "filter", ...all, filter: { kind: "stopBand", ...edit.passBand }, scale: "none" },
    { kind: "filter", ...all, filter: { kind: "oneFormant", ...edit.oneFormant }, scale: "peak" },
    { kind: "filter", ...all, filter: { kind: "preEmphasis", from: edit.emphasisFrom }, scale: "intensity" },
    { kind: "filter", ...all, filter: { kind: "deEmphasis", from: edit.emphasisFrom }, scale: "peak" },
    { kind: "reduceNoise", ...all, settings: edit.noise },
    { kind: "subtractMean" },
    { kind: "append", at: "start", source: "other", overlap: edit.overlap },
    { kind: "extractChannel", channel: 1 },
    { kind: "addChannels", source: "mono" },
    { kind: "mono" },
    { kind: "resample", sampleRate: 22050, precision: edit.resamplePrecision },
    { kind: "lengthen", factor, floor, ceiling },
    { kind: "manipulation", settings: rawAc, edits: null, pitch: [{ time: 0.1, value: 150 }], duration: [] },
    { kind: "formants", settings: standard.formant, lines: [null, null] },
    { kind: "scaleIntensity", dB: edit.intensity },
    { kind: "scalePeak", peak: edit.peak },
  ];
  const sources = {
    other: { recording: other.id, convert: true },
    mono: { recording: other.id, steps: [], from: 0, to: 0.5, convert: false },
  };
  for (let n = 1; n <= kinds.length; n++) {
    const steps = kinds.slice(0, n);
    // The two channels cannot join a sound with another sampling frequency.
    if (steps.at(-1)!.kind === "addChannels") {
      const problem = await reason(engine.edit(id, steps, sources));
      if (problem !== "no error") {
        expect(problem).toMatch(/sampling frequencies/);
        sources.mono.convert = true;
      }
    }
    const result = await engine.edit(id, steps, sources).catch((e: Error) => {
      throw new Error(`${kinds[n - 1]!.kind}: ${e.message}`);
    });
    expect(result.changes).toHaveLength(n);
  }
  const { id: last } = await engine.edit(id, kinds, sources);
  const peak = (await engine.samples(last, 0, 99))[0]!.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
  expect(peak).toBeCloseTo(0.99, 6);
});

test("one channel as a recording, and zero crossings", async () => {
  const { id, duration } = await engine.open(await file("audio/stereo_offset.wav"));
  const right = await engine.oneChannel(id, 1);
  expect(right).toMatchObject({ channels: 1, duration });
  expect((await engine.samples(right.id, 0, 1))[0]!).toEqual((await engine.samples(id, 0, 1))[1]!);
  const measured = async (id: number) => (await engine.measure(id, settings, 0, duration)).intensity.mean!;
  expect(await measured(right.id)).not.toBeCloseTo(await measured(id), 3);
  const [found, none] = await engine.nearestZeroCrossings(right.id, 0, [0.2, -5]);
  expect(Math.abs(found! - 0.2)).toBeLessThan(0.02);
  expect(none).toBeNaN();
  const near = (await engine.samples(right.id, found! - 1e-4, found! + 1e-4))[0]!;
  expect(Math.min(...near) * Math.max(...near)).toBeLessThanOrEqual(0);
  expect(await reason(engine.oneChannel(id, 2))).toBe("There is no such channel.");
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

test("pitch is corrected by hand", async () => {
  const { id, duration } = await engine.open(await file("audio/sentence_male.wav"));
  const pitch = settings.pitch;
  const measured = await engine.pitch(id, pitch);
  const all = await engine.pitchCandidates(id, pitch, null, 0, duration);
  expect(all.axis).toEqual(measured.axis);
  expect(all.starts.length).toBe(measured.axis.nx + 1);
  expect(all.starts[measured.axis.nx]).toBe(all.hz.length);
  expect(all.chosen.every((c) => c === 0)).toBe(true);

  // A click on another candidate, in a part of the recording.
  const frame = measured.hz.findIndex((f, i) => !Number.isNaN(f) && all.starts[i + 1]! - all.starts[i]! > 2);
  const time = measured.axis.x1 + frame * measured.axis.dx;
  const some = await engine.pitchCandidates(id, pitch, null, time - 0.05, time + 0.05);
  const at = frame - some.first;
  const candidate = [...some.hz.slice(some.starts[at], some.starts[at + 1])].findIndex((f, k) => k > 0 && f > 0);
  const { edits, changed, without } = await engine.changePitch(id, pitch, null, { choose: { frame, candidate } });
  expect([edits.corrections.length, changed, without]).toEqual([1, 1, 0]);
  expect(edits.corrections[0]!.frequency).toBeCloseTo(some.hz[some.starts[at]! + candidate]!, 3);
  const corrected = await engine.editedPitch(id, pitch, edits);
  expect(corrected.hz[frame]).toBe(edits.corrections[0]!.frequency);
  expect(corrected.edited.reduce((a, b) => a + b, 0)).toBe(1);
  const again = await engine.pitchCandidates(id, pitch, edits, time, time);
  expect([again.first, again.chosen[0]]).toEqual([frame, candidate]);

  // Unvoice everything and voice it again; then the statistics follow.
  const none = await engine.changePitch(id, pitch, edits, { move: "unvoice", from: 0, to: duration });
  const pitchEdits = none.edits;
  expect((await engine.measure(id, { ...settings, pitchEdits }, 0, duration)).pitch.hertz.mean).toBeNull();
  expect((await engine.pitchPoints(id, pitch, null, "main", pitchEdits)).length).toBe(0);
  const voice = await engine.changePitch(id, pitch, pitchEdits, { move: "voice", from: 0, to: duration });
  expect(voice.changed + voice.without).toBe(measured.axis.nx);
  const back = await engine.changePitch(id, pitch, voice.edits, { move: "measured", from: 0, to: duration });
  expect(back.edits.corrections).toEqual([]);

  const steps = [{ kind: "killOctaveJumps" as const }, { kind: "smooth" as const, bandwidth: 10 }];
  const smooth = await engine.editedPitch(id, pitch, { corrections: [], steps });
  expect(smooth.edited).toContain(2);
  const m = await engine.measure(id, { ...settings, pitchEdits: { corrections: [], steps } }, 0, duration);
  expect(m.pitch.semitones.meanAbsoluteSlope).toBeLessThan(
    (await engine.measure(id, settings, 0, duration)).pitch.semitones.meanAbsoluteSlope!,
  );
  expect(m.pitchSlopeWithoutOctaveJumps).toBeGreaterThan(0);

  // Another analysis has other candidates.
  const other = { ...pitch, floor: 60 };
  expect(await reason(engine.editedPitch(id, other, edits))).toMatch(/1 of 1 pitch corrections do not fit/);
  const fit = await engine.fitPitchEdits(id, other, edits);
  expect(fit.edits.corrections.length + fit.lost.length).toBeGreaterThan(0);
  await engine.editedPitch(id, other, fit.edits);
  const lost = await engine.fitPitchEdits(id, other, { ...edits, corrections: [{ ...edits.corrections[0]!, frequency: 7 }] });
  expect(lost.lost.length).toBe(1);
  // Other costs leave them.
  const costs = { ...pitch, octaveJumpCost: 0.5 };
  expect((await engine.fitPitchEdits(id, costs, edits)).lost).toEqual([]);
  expect(await engine.writePitch(id, pitch, edits)).toStartWith('File type = "ooTextFile"\nObject class = "Pitch 1"\n\n0\n');
});

test("pulses are corrected by hand", async () => {
  const { id, duration } = await engine.open(await file("audio/voice_low.wav"));
  const measured = await engine.pulses(id, settings.voice, null, 0, duration);
  expect(measured.times.length).toBeGreaterThan(20);
  const third = measured.times[2]!;
  const without = await engine.changePulses(id, settings.voice, null, { removeNear: third + 1e-4 });
  expect(without).toEqual({ edits: { removed: [third], added: [] }, changed: 1 });
  const time = (measured.times[0]! + measured.times[1]!) / 2;
  const { edits: pulseEdits } = await engine.changePulses(id, settings.voice, without.edits, { add: time });
  const now = await engine.pulses(id, settings.voice, pulseEdits, 0, duration);
  expect(now.times.length).toBe(measured.times.length);
  expect([...now.added].indexOf(1)).toBe(1);
  expect([...now.removed]).toEqual([third]);
  const before = await engine.measure(id, settings, 0, duration);
  const after = await engine.measure(id, { ...settings, pulseEdits }, 0, duration);
  expect(after.voice!.pulses).toBe(before.voice!.pulses);
  expect(after.voice!.jitterLocal).not.toBe(before.voice!.jitterLocal);
  expect(after.voice!.medianPitch).toBe(before.voice!.medianPitch);
  const back = await engine.changePulses(id, settings.voice, pulseEdits, { measured: { from: 0, to: duration } });
  expect(back).toEqual({ edits: { removed: [], added: [] }, changed: 2 });
  const other = { ...settings.voice, floor: 60 };
  expect((await engine.fitPulseEdits(id, other, { removed: [-1], added: [time] })).lost).toEqual([-1]);
});
