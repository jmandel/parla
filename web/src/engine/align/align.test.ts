// The synthesiser and the alignment as the app runs them, against Praat: the same answers as in crates/parla-espeak and
// crates/parla-core/tests/align.rs. Needs web/scripts/build-wasm.sh and build-align.sh to have run.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import initEngine, { Engine } from "../pkg/parla_wasm.js";
import { type Interval, type IntervalTier, SupersededError, type TextGrid } from "../types";
import { Client } from "../client";
import { Alignments } from "./aligner";
import { ALIGN_LANGUAGES, alignDownload, type AlignProgress } from "./index";
import { FILES } from "./pkg/files";
import { Synthesiser, unpack, type Voice } from "./espeak";

const root = new URL("../../../../", import.meta.url).pathname;
const pkg = `${import.meta.dir}/pkg`;
const lines = async (path: string) => (await Bun.file(`${root}${path}`).text()).split("\n").filter(Boolean);
const load = async (name: string) => Bun.gunzipSync(await Bun.file(`${pkg}/${name}.gz`).bytes());
const module = async (name: string) => new WebAssembly.Module(await load(`${name}.wasm`));

let engine: Engine;
let alignments: Alignments;

beforeAll(async () => {
  await initEngine({ module_or_path: await Bun.file(`${root}web/src/engine/pkg/parla_wasm_bg.wasm`).arrayBuffer() });
  engine = new Engine();
  alignments = new Alignments(await module("parla_align"), await module("espeak"));
  for (const name of ["common", "en", "es"]) alignments.add(name, await load(`${name}.data`));
});

const language = (name: string) => ALIGN_LANGUAGES.find((l) => l.name === name)!;

test("the synthesiser asks nothing of its host", async () => {
  expect(WebAssembly.Module.imports(await module("espeak"))).toEqual([]);
});

test("it speaks as in Praat, one text after the other", async () => {
  const files = await Promise.all(["common", "en", "es"].map((n) => load(`${n}.data`)));
  const variants = new Map<string, string>();
  for (const { name, bytes } of files.flatMap(unpack)) {
    const code = name.split("voices/!v/")[1];
    const own = /^\s*name[ \t]+(.*?)\s*$/m.exec(new TextDecoder().decode(bytes))?.[1] ?? code;
    if (code) variants.set(own![0]!.toUpperCase() + own!.slice(1), code);
  }
  const synthesiser = new Synthesiser(await module("espeak"), files);
  const folder = process.env.PARLA_SPEECH_CASES;
  const read = async (file: string, standard: string) =>
    folder ? (await Bun.file(`${folder}/${file}`).text()).split("\n").filter(Boolean) : lines(standard);
  const cases = (await read("speech_cases.tsv", "parity/scripts/speech_cases.tsv")).slice(1);
  const expected = (await read("speech.txt", "parity/expected/speech/speech.txt")).join("\n").split(/^case /m).slice(1);
  expect(expected.length).toBe(cases.length);
  cases.forEach((line, i) => {
    const [name, voice, format, gap, pitch, range, rate, codes, text] = line.split("\t") as string[];
    const settings: Voice = {
      language: language(name!).code,
      variant: variants.get(voice!)!,
      format: format === "text only" ? "text" : format === "phoneme codes only" ? "phonemes" : "tagged",
      wordGap: Math.trunc(Number(gap) * 100),
      pitch: Math.trunc((49.5 / Math.log10(2)) * Math.log10(Number(pitch)) + 49.5),
      range: Math.trunc(Number(range) * 49.5),
      ipa: codes === "IPA",
    };
    const speech = synthesiser.speak(settings, text!.replaceAll("\\n", "\n"), Number(rate));
    const sum = speech.samples.reduce((a, x) => a + x, 0);
    const weighted = speech.samples.reduce((a, x, j) => a + x * ((j + 1) % 8191), 0);
    const [head, ...events] = expected[i]!.split("\n");
    expect(`${i + 1} ${speech.samples.length} ${sum} ${weighted}`).toBe(head!);
    const wanted = events.filter((e) => e.startsWith("e ")).map((e) => e.split(" ").slice(1, 5).map(Number));
    const ours = wanted.map((_, j) => [...speech.events.subarray(6 * j, 6 * j + 4)]);
    expect(speech.events.length).toBe(6 * wanted.length);
    expect(ours).toEqual(wanted);
  });
});

test("words and phones have the times of Praat", async () => {
  let compared = 0;
  let worst = 0;
  for (const [i, line] of (await lines("parity/scripts/align_cases.tsv")).slice(1).entries()) {
    const [name, recording, from, to, languageName, text] = line.split("\t") as [string, string, string, string, string, string];
    // The first is made in Praat; the other is refused there.
    if (recording === "pauses" || name === "stereo") continue;
    const info = engine.open(i, await Bun.file(root + recording).bytes()) as { duration: number };
    const job = engine.alignJob(i, Number(from), Number(to) || info.duration) as Float64Array;
    const { alignment: ours } = alignments.align({ job, text: text.replaceAll("\\n", "\n"), language: language(languageName).code });
    const praat: Record<string, Interval[]> = { word: [], phone: [] };
    for (const l of await lines(`parity/expected/align/${name}.txt`)) {
      const [key, start, end, label] = l.split("\t") as [string, string, string, string];
      const inside = Number(start) >= Number(from) && (Number(to) === 0 || Number(end) <= Number(to));
      if (praat[key] && inside) praat[key].push({ start: Number(start), end: Number(end), text: label.replaceAll("\\n", "\n") });
    }
    for (const [ourTier, praatTier] of [[ours.words, praat.word!], [ours.phones, praat.phone!]] as const) {
      expect(ourTier.map((x) => x.text)).toEqual(praatTier.map((x) => x.text));
      ourTier.forEach((x, j) => {
        worst = Math.max(worst, Math.abs(x.start - praatTier[j]!.start), Math.abs(x.end - praatTier[j]!.end));
        compared++;
      });
    }
  }
  console.log(`${compared} intervals compared, largest difference ${worst} s`);
  expect(compared).toBeGreaterThan(400);
  expect(worst).toBeLessThan(1e-9);
});

describe("the function for the interface, with a real worker", () => {
  const client = new Client();
  const text = "They were following the shore of a lake.";
  const open = async () => (await client.open(await Bun.file(`${root}web/samples/sentence_woman.wav`).arrayBuffer())).id;
  afterAll(() => client.terminate());

  test("loads what it needs once, with progress, and gives tiers", async () => {
    const id = await open();
    const total = await alignDownload();
    const names = ["align.worker.js", "parla_align.wasm", "espeak.wasm", "common.data", "en.data"];
    expect(total).toBe(names.reduce((sum, name) => sum + Bun.file(`${pkg}/${name}.gz`).size, 0));
    expect(total).toBe(names.reduce((sum, name) => sum + FILES[name]!.bytes, 0));
    const steps: AlignProgress[] = [];
    const first = await client.align(id, 0, 2.1350625, text, { progress: (p) => steps.push(p) });
    expect(steps[0]).toEqual({ step: "download", loaded: 0, total });
    expect(steps.at(-2)).toEqual({ step: "download", loaded: total, total });
    expect(steps.at(-1)).toEqual({ step: "align" });
    expect(first.words.intervals.map((x) => x.text)).toEqual(["They", "were", "following", "the", "shore", "of a", "lake."]);
    expect(first.phones.intervals.length).toBe(19);
    steps.length = 0;
    const again = await client.align(id, 0, 2.1350625, text, { progress: (p) => steps.push(p) });
    expect(steps).toEqual([{ step: "align" }]);
    expect(again).toEqual(first);
    expect(await alignDownload()).toBe(0);
    expect(await alignDownload("roa/es")).toBe(FILES["es.data"]!.bytes);
  });

  test("puts the result where Praat does, and the silence outside apart if wanted", async () => {
    const id = await open();
    const intervals = [{ start: 0, end: 0.5, text: "" }, { start: 0.5, end: 1.5, text: "following the shore" }, { start: 1.5, end: 2.1350625, text: "" }];
    const grid: TextGrid = { xmin: 0, xmax: 2.1350625, tiers: [{ type: "intervals", name: "text", intervals }] };
    const result = await client.align(id, 0.5, 1.5, "following the shore", { into: { grid, tier: 0, interval: 1 } });
    expect(result.grid!.tiers.map((t) => t.name)).toEqual(["text", "text/word", "text/phon"]);
    const words = (result.grid!.tiers[1] as IntervalTier).intervals;
    expect(words.map((x) => x.text)).toEqual(["", "following", "the", "shore", ""]);
    const apart = await client.align(id, 0, 2.1350625, text, { separateSilence: true });
    expect([apart.words.intervals[0]!.text, apart.words.intervals.at(-1)!.text]).toEqual(["", ""]);
    expect(apart.words.intervals[0]!.end).toBe(apart.sounding.from);
  });

  test("stops at once, and goes on afterwards", async () => {
    const id = await open();
    const long = `${text} `.repeat(400);
    const stop = new AbortController();
    const ended = await Promise.allSettled([
      client.align(id, 0, 0, long, { signal: stop.signal, progress: () => setTimeout(() => stop.abort(), 20) }),
      client.align(id, 0, 0, text, { signal: stop.signal }),
      client.align(id, 0, 2.1350625, text),
    ]);
    const reasons = ended.slice(0, 2).map((e) => e.status === "rejected" && e.reason instanceof SupersededError);
    expect(reasons).toEqual([true, true]);
    expect(ended[2]!.status).toBe("fulfilled");
  });

  test("errors are messages for the user", async () => {
    const id = await open();
    const reason = (p: Promise<unknown>) => p.then(() => "no error", (e: Error) => e.message);
    expect(await reason(client.align(id, 0, 1, " "))).toBe("There is no text to align.");
    expect(await reason(client.align(id, 5, 6, "a"))).toContain("outside");
    expect(await reason(client.align(id, 0, 1, "а", { language: "zle/ru" }))).toBe("This language is not available.");
    expect((await client.align(id, 0, 1, "lake")).words.intervals.length).toBe(1);
  });
});
