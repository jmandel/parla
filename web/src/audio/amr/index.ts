// AMR, narrow and wide band: what recorders of phones write, in files of its own (.amr, .awb) or in 3GP and M4A. Neither the engine
// nor browsers read it. The decoder (third_party/opencore-amr) is loaded when somebody opens such a file.
import { Downloads } from "../../engine/downloads";
import wasm from "./pkg/amr.wasm.gz" with { type: "file" };

export interface Frames {
  wide: boolean;
  /** One after the other, each with the byte that names its type. */
  bytes: Uint8Array<ArrayBuffer>;
}

const text = (b: Uint8Array, at: number, length: number) => String.fromCharCode(...b.subarray(at, at + length));

function joined(format: string, parts: Uint8Array[]): Frames {
  const bytes = new Uint8Array(parts.reduce((sum, p) => sum + p.length, 0));
  let at = 0;
  for (const p of parts) {
    bytes.set(p, at);
    at += p.length;
  }
  return { wide: format === "sawb", bytes };
}

/** The frames in a file; null if it has no AMR. Damaged tables give what can be found, or null. */
export function amrFrames(file: Uint8Array<ArrayBuffer>): Frames | null {
  for (const [mark, wide] of [["#!AMR-WB\n", true], ["#!AMR\n", false]] as const) {
    if (text(file, 0, mark.length) === mark) return { wide, bytes: file.slice(mark.length) };
  }
  const view = new DataView(file.buffer, file.byteOffset, file.byteLength);
  type Box = { type: string; from: number; to: number };
  const boxes = (from: number, to: number): Box[] => {
    const all: Box[] = [];
    while (from + 8 <= to) {
      let [size, head] = [view.getUint32(from), 8];
      if (size === 1 && from + 16 <= to) [size, head] = [Number(view.getBigUint64(from + 8)), 16];
      else if (size === 0) size = to - from;
      if (size < head || from + size > to) break;
      all.push({ type: text(file, from + 4, 4), from: from + head, to: from + size });
      from += size;
    }
    return all;
  };
  const inside = (all: Box[], ...path: string[]): Box[] => path.reduce((found, type) => found.filter((b) => b.type === type).flatMap((b) => boxes(b.from, b.to)), all);
  try {
    if (text(file, 4, 4) !== "ftyp") return null;
    for (const track of inside(boxes(0, file.length), "moov").filter((b) => b.type === "trak")) {
      const tables = new Map(inside(boxes(track.from, track.to), "mdia", "minf", "stbl").map((b) => [b.type, b.from]));
      const format = tables.has("stsd") ? text(file, tables.get("stsd")! + 12, 4) : "";
      if (format !== "samr" && format !== "sawb") continue;
      const [sizes, chunks, places] = [tables.get("stsz")!, tables.get("stsc")!, tables.get("stco") ?? tables.get("co64")!];
      const long = !tables.has("stco");
      // Damaged tables can claim any number.
      const [same, count] = [view.getUint32(sizes + 4), Math.min(view.getUint32(sizes + 8), file.length)];
      const [runs, chunkCount] = [view.getUint32(chunks + 4), view.getUint32(places + 4)];
      const parts: Uint8Array[] = [];
      let sample = 0;
      for (let chunk = 0, run = 0; chunk < chunkCount && sample < count; chunk++) {
        while (run + 1 < runs && view.getUint32(chunks + 8 + (run + 1) * 12) <= chunk + 1) run++;
        let at = long ? Number(view.getBigUint64(places + 8 + chunk * 8)) : view.getUint32(places + 8 + chunk * 4);
        for (let k = view.getUint32(chunks + 8 + run * 12 + 4); k > 0 && sample < count; k--, sample++) {
          const size = same || view.getUint32(sizes + 12 + sample * 4);
          if (at + size > file.length) return joined(format, parts);
          parts.push(file.subarray(at, at + size));
          at += size;
        }
      }
      return joined(format, parts);
    }
  } catch (e) {
    if (!(e instanceof RangeError)) throw e;
  }
  return null;
}

interface Decoder {
  memory: WebAssembly.Memory;
  _initialize(): void;
  parla_alloc(bytes: number): number;
  parla_samples(frames: number, bytes: number, wide: number): number;
  parla_decode(frames: number, bytes: number, wide: number, samples: number): number;
}

export function decodeAmr(module: WebAssembly.Module, { wide, bytes }: Frames): { channels: Float32Array[]; sampleRate: number } | null {
  // A new one for each file: its memory goes when it is done.
  const d = new WebAssembly.Instance(module, {}).exports as unknown as Decoder;
  d._initialize();
  const input = d.parla_alloc(bytes.length);
  if (!input) return null;
  new Uint8Array(d.memory.buffer).set(bytes, input);
  const count = d.parla_samples(input, bytes.length, Number(wide));
  const output = d.parla_alloc(count * 2);
  if (!count || !output || !d.parla_decode(input, bytes.length, Number(wide), output)) return null;
  return { channels: [Float32Array.from(new Int16Array(d.memory.buffer, output, count), (v) => v / 32768)], sampleRate: wide ? 16000 : 8000 };
}

const FILE = "amr.wasm";
const downloads = new Downloads({ [FILE]: { url: wasm, bytes: 0 } }, "The files for reading this recording could not be loaded. Check the connection and try again.");

/** null if the file has no AMR. */
export async function readAmr(file: ArrayBuffer): Promise<{ channels: Float32Array[]; sampleRate: number } | null> {
  const frames = amrFrames(new Uint8Array(file));
  if (!frames) return null;
  await downloads.load([FILE]);
  return decodeAmr(await WebAssembly.compile(await downloads.content(FILE)), frames);
}
