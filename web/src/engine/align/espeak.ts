// The synthesiser: Praat's copy of eSpeak NG, compiled from third_party/espeak-ng. The module asks nothing of its host.

interface Exports {
  memory: WebAssembly.Memory;
  _initialize(): void;
  parla_allocate(size: number): number;
  parla_free(at: number): void;
  parla_add_file(name: number, data: number, size: number): number;
  parla_synthesise(
    voice: number, text: number, wordsPerMinute: number, pitch: number, range: number, wordGap: number,
    ssml: number, phonemeCodes: number, ipa: number, seed: number,
  ): number;
  parla_sample_rate(): number;
  parla_samples(): number;
  parla_number_of_samples(): number;
  parla_events(): number;
  parla_number_of_events(): number;
  parla_missing(): number;
}

export interface Speech {
  sampleRate: number;
  samples: Int16Array;
  /** Six numbers each: kind, place in the text, milliseconds, sample, and a name of 8 bytes. */
  events: Int32Array;
}

/** What Praat lets a person choose; the values in "Align interval" are the standard. */
export interface Voice {
  /** eSpeak's code with its family, such as "gmw/en-US". */
  language: string;
  /** Such as "f1" for Praat's "Female1". */
  variant: string;
  /** Between words, in units of 10 ms. */
  wordGap: number;
  /** Pitch and its range, from 0 to 99. */
  pitch: number;
  range: number;
  format: "text" | "phonemes" | "tagged";
  ipa: boolean;
}

export const STANDARD: Omit<Voice, "language"> = {
  variant: "f1",
  wordGap: 1,
  pitch: 49,
  range: 49,
  format: "tagged",
  ipa: true,
};

/** Another language is needed too, for words in another alphabet. */
export class MissingDictionary extends Error {
  constructor(readonly dictionary: string) {
    super(`The synthesiser needs the data for "${dictionary}".`);
  }
}

const EVENT_BYTES = 24;
const encoder = new TextEncoder();

/** One instance speaks as Praat does after it has started: the same text sounds slightly different the next time. */
export class Synthesiser {
  #exports: Exports;

  constructor(module: WebAssembly.Module, data: Uint8Array[]) {
    this.#exports = new WebAssembly.Instance(module, {}).exports as unknown as Exports;
    this.#exports._initialize();
    for (const { name, bytes } of data.flatMap(unpack)) {
      // These stay in the module's memory.
      this.#exports.parla_add_file(this.#string(`./data/${name}`), this.#copy(bytes), bytes.length);
    }
  }

  speak(voice: Voice, text: string, wordsPerMinute: number): Speech {
    const e = this.#exports;
    const strings = [this.#string(`${voice.language}+${voice.variant}`), this.#string(text)] as const;
    const status = e.parla_synthesise(
      ...strings, wordsPerMinute, voice.pitch, voice.range, voice.wordGap,
      Number(voice.format === "tagged"), Number(voice.format !== "text"), Number(voice.ipa), 0,
    );
    strings.forEach((at) => e.parla_free(at));
    if (status === 2) throw new MissingDictionary(/([^/]*)_dict$/.exec(this.#text(e.parla_missing()))?.[1] ?? "");
    if (status !== 0) throw new Error("The synthesiser cannot speak this text.");
    // Copies: the memory is used again.
    return {
      sampleRate: e.parla_sample_rate(),
      samples: new Int16Array(e.memory.buffer, e.parla_samples(), e.parla_number_of_samples()).slice(),
      events: new Int32Array(e.memory.buffer, e.parla_events(), (e.parla_number_of_events() * EVENT_BYTES) / 4).slice(),
    };
  }

  #copy(bytes: Uint8Array): number {
    const at = this.#exports.parla_allocate(bytes.length);
    if (at === 0) throw new Error("There is not enough memory for the synthesiser.");
    new Uint8Array(this.#exports.memory.buffer).set(bytes, at);
    return at;
  }

  #string(text: string): number {
    return this.#copy(encoder.encode(`${text.replaceAll("\0", "")}\0`));
  }

  #text(at: number): string {
    const bytes = new Uint8Array(this.#exports.memory.buffer, at);
    return new TextDecoder().decode(bytes.subarray(0, bytes.indexOf(0)));
  }
}

export interface DataFile {
  name: string;
  bytes: Uint8Array;
}

/** Files in one: for each, the lengths of name and content in 4 bytes, then both. */
export function pack(files: DataFile[]): Uint8Array {
  const parts = files.flatMap(({ name, bytes }) => {
    const encoded = encoder.encode(name);
    const lengths = new DataView(new ArrayBuffer(8));
    lengths.setUint32(0, encoded.length, true);
    lengths.setUint32(4, bytes.length, true);
    return [new Uint8Array(lengths.buffer), encoded, bytes];
  });
  const packed = new Uint8Array(parts.reduce((sum, p) => sum + p.length, 0));
  let at = 0;
  for (const part of parts) {
    packed.set(part, at);
    at += part.length;
  }
  return packed;
}

export function unpack(packed: Uint8Array): DataFile[] {
  const view = new DataView(packed.buffer, packed.byteOffset, packed.length);
  const files: DataFile[] = [];
  for (let at = 0; at < packed.length; ) {
    const [name, content] = [view.getUint32(at, true), view.getUint32(at + 4, true)];
    const start = at + 8 + name;
    files.push({
      name: new TextDecoder().decode(packed.subarray(at + 8, start)),
      bytes: packed.subarray(start, start + content),
    });
    at = start + content;
  }
  return files;
}
