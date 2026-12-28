// The MFA aligner as the app runs it: the same bits as the native program (crates/parla-mfa/tests/mfa.rs), which gives the boundaries
// of MFA itself with the full model. Needs web/scripts/build-wasm.sh, build-align.sh and build-mfa.sh to have run.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Client } from "../client";
import initEngine, { Engine } from "../pkg/parla_wasm.js";
import { SupersededError } from "../types";
import { type Alignment, Alignments } from "./aligner";
import { mfaDownload, type MfaProgress, NoAlignment } from "./index";
import { FILES } from "./pkg/files";

const root = new URL("../../../../", import.meta.url).pathname;
const lines = async (path: string) => (await Bun.file(`${root}${path}`).text()).split("\n").filter(Boolean);
const load = async (folder: string, name: string) => Bun.gunzipSync(await Bun.file(`${import.meta.dir}/${folder}/pkg/${name}.gz`).bytes());
const module = async (folder: string, name: string) => new WebAssembly.Module(await load(folder, name));

let engine: Engine;
let alignments: Alignments;

beforeAll(async () => {
  await initEngine({ module_or_path: await Bun.file(`${root}web/src/engine/pkg/parla_wasm_bg.wasm`).arrayBuffer() });
  engine = new Engine();
  const voice = [await load("../align", "common.data"), await load("../align", "en.data")];
  const model = [await load(".", "model.data"), await load(".", "dictionary.data")] as const;
  alignments = new Alignments(await module(".", "parla_mfa.wasm"), ...model, await module("../align", "espeak.wasm"), voice);
});

const report = ({ likelihood, words, phones, unknown }: Alignment) => [
  `likelihood\t${likelihood}`,
  ...Object.entries({ word: words, phone: phones, unknown }).flatMap(([kind, tier]) => tier.map((i) => `${kind}\t${i.start}\t${i.end}\t${i.text}`)),
];

async function align(id: number, line: string): Promise<string[]> {
  const [name, recording, start, end, text] = line.split("\t") as [string, string, string, string, string];
  const info = engine.open(id, await Bun.file(root + recording).bytes()) as { duration: number };
  const [from, to] = [Number(start), Number(end) || info.duration];
  try {
    const samples = engine.transcribeJob(id, from, to) as Float32Array;
    return [`case\t${name}`, ...report(alignments.align({ samples, from, to, text }))];
  } catch (e) {
    return [`case\t${name}`, `error\t${(e as Error).message}`];
  }
}

test("every case has the bits of the native program, whatever was aligned before", async () => {
  const cases = (await lines("parity/mfa/cases.tsv")).slice(1);
  const expected = await lines("parity/mfa/expected/packed.txt");
  const results = [];
  for (const [i, line] of cases.entries()) results.push(await align(i, line));
  expect(results.flat()).toEqual(expected);
  for (const [i, line] of [...cases.entries()].reverse()) expect(await align(i, line)).toEqual(results[i]!);
});

describe("the function for the interface, with a real worker", () => {
  const client = new Client();
  const text = "They were following the shore of a lake.";
  const end = 2.1350625;
  const open = async () => (await client.open(await Bun.file(`${root}web/samples/sentence_woman.wav`).arrayBuffer())).id;
  const reason = (p: Promise<unknown>) => p.then(() => null, (e: Error) => e);
  afterAll(() => client.terminate());

  test("loads what it needs once, with progress, and gives tiers", async () => {
    const id = await open();
    const total = await mfaDownload();
    expect(total).toBeLessThan(9e6);
    expect(total).toBeGreaterThan(Object.values(FILES).reduce((sum, f) => sum + f!.bytes, 0));
    const steps: MfaProgress[] = [];
    const first = await client.alignMfa(id, 0, end, text, { progress: (p) => steps.push(p) });
    expect(steps[0]).toEqual({ step: "download", loaded: 0, total });
    expect(steps.at(-2)).toEqual({ step: "download", loaded: total, total });
    expect(steps.at(-1)).toEqual({ step: "align" });
    expect(first.words.intervals.map((x) => x.text)).toEqual(["", ...text.split(" "), ""]);
    expect(first.phones.intervals.map((x) => x.text).join(" ")).toContain("F AA1 L OW0 IH0 NG");
    expect([first.words.intervals[0]!.start, first.words.intervals.at(-1)!.end]).toEqual([0, end]);
    expect(first.sounding).toEqual({ from: first.words.intervals[1]!.start, to: first.words.intervals.at(-1)!.start });
    expect(first.unknown).toEqual([]);
    steps.length = 0;
    expect(await client.alignMfa(id, 0, end, text, { progress: (p) => steps.push(p) })).toEqual(first);
    expect(steps).toEqual([{ step: "align" }]);
    expect(await mfaDownload()).toBe(0);
  });

  test("part of a recording, and words that the dictionary lacks", async () => {
    const id = await open();
    const { words, phones, unknown } = await client.alignMfa(id, 0.5, 1.5, "followink the shore");
    const [first, last] = [words.intervals[0]!, words.intervals.at(-1)!];
    expect([first.start, last.end, phones.intervals[0]!.start, phones.intervals.at(-1)!.end]).toEqual([0.5, 1.5, 0.5, 1.5]);
    expect(unknown).toEqual([words.intervals.find((w) => w.text === "followink")!]);
    expect(phones.intervals.map((p) => p.text)).not.toContain("spn");
  });

  test("stops at once, and goes on afterwards", async () => {
    const id = await open();
    const stop = new AbortController();
    const ended = await Promise.allSettled([
      client.alignMfa(id, 0, end, `${text} `.repeat(20), { signal: stop.signal, progress: () => stop.abort() }),
      client.alignMfa(id, 0, end, text, { signal: stop.signal }),
      client.alignMfa(id, 0, end, text),
    ]);
    expect(ended.slice(0, 2).map((e) => e.status === "rejected" && e.reason instanceof SupersededError)).toEqual([true, true]);
    expect(ended[2]!.status).toBe("fulfilled");
  });

  test("without a result, it says why", async () => {
    const id = await open();
    for (const [from, to, said, message] of [
      [0, end, " ", "There is no text to align."],
      [0, end, "...", "There is no text to align."],
      [1, 1, "a", "There is no sound here."],
      [0.5, 0.6, text, "The recording is too short for this text."],
    ] as const) {
      const e = await reason(client.alignMfa(id, from, to, said));
      expect(e).toBeInstanceOf(NoAlignment);
      expect(e!.message).toBe(message);
    }
    expect((await client.alignMfa(id, 0, end, text)).words.intervals.length).toBe(10);
  });
});
