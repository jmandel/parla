// The real engine in a real worker. Needs web/scripts/build-wasm.sh to have run.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { Client } from "./client";
import { type DefaultSettings, type FormantGrid, type Measurements, type Settings, SupersededError } from "./types";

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
