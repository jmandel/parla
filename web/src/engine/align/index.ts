// Aligning a text, for the interface. The files are loaded at the first use, with progress, and kept for use without a
// connection (src/offline/service-worker.js). Everything is computed in one worker, which can be stopped.
import { address } from "../host";
import { type IntervalTier, SupersededError, type TextGrid } from "../types";
import type { Work } from "./aligner";
import { FILES, LANGUAGES } from "./pkg/files";
import type { Reply, Request } from "./worker";

export interface AlignOptions {
  /** One of `ALIGN_LANGUAGES`; "gmw/en-US" if not given. */
  language?: string;
  /** Unlike Praat: the silence before the first and after the last word in intervals of its own, without a label. */
  separateSilence?: boolean;
  /** Also puts the result into this TextGrid: into the tiers "NAME/word" and "NAME/phon", where NAME is that of `tier`, as Praat does. */
  into?: { grid: TextGrid; tier: number; interval: number };
  progress?(progress: AlignProgress): void;
  /** Stops at once, also while files are loading; the promise is rejected with a `SupersededError`. */
  signal?: AbortSignal;
}

/** Bytes to load, only the first time; then the computation, which takes about a hundredth of the duration of a
 * sentence and a thirtieth of that of a minute. */
export type AlignProgress = { step: "download"; loaded: number; total: number } | { step: "align" };

export interface AlignedText {
  /** From `from` to `to` without gaps, in the time of the recording. */
  words: IntervalTier;
  phones: IntervalTier;
  /** Where there is sound, by its loudness. */
  sounding: { from: number; to: number };
  /** With `into`. */
  grid?: TextGrid;
}

export interface AlignLanguage {
  /** eSpeak's code, such as "gmw/en-US". */
  code: string;
  /** As in Praat, such as "English (America)". */
  name: string;
  /** Which data it needs. */
  dictionary: string;
}

export const ALIGN_LANGUAGES: readonly AlignLanguage[] = LANGUAGES;
const STANDARD_LANGUAGE = "gmw/en-US";

const PROGRAM = ["align.worker.js", "parla_align.wasm", "espeak.wasm"];
const needed = (dictionaries: string[]) => [...PROGRAM, "common.data", ...dictionaries.map((d) => `${d}.data`)];
const bytesOf = (names: string[]) => names.reduce((sum, name) => sum + file(name).bytes, 0);

const UNAVAILABLE = "The files for aligning a text could not be loaded. Check the connection and try again.";
const CRASHED = "The alignment stopped, because the recording is too long for the memory of this page or because of an error in the program. You can go on working.";

function file(name: string): { url: string; bytes: number } {
  const known = FILES[name];
  if (!known) throw new Error(`The language data "${name.replace(".data", "")}" are not available here.`);
  return known;
}

function dictionaryOf(code: string): string {
  const language = LANGUAGES.find((l) => l.code === code);
  if (!language) throw new Error("This language is not available.");
  return language.dictionary;
}

/** Bytes that aligning in this language still has to load; 0 if everything is there, also from an earlier visit. */
export async function alignDownload(language = STANDARD_LANGUAGE): Promise<number> {
  const missing = needed([dictionaryOf(language)]).filter((name) => !contents.has(name));
  const kept = await Promise.all(missing.map((name) => isKept(file(name).url)));
  return bytesOf(missing.filter((_, i) => !kept[i]));
}

async function isKept(url: string): Promise<boolean> {
  try {
    return (await caches.match(address(url), { ignoreSearch: true })) !== undefined;
  } catch {
    return false; // no service worker or private window
  }
}

/** Files that were loaded and unpacked. */
const contents = new Map<string, Promise<Uint8Array<ArrayBuffer>>>();

/** All of these. Those that were complete stay if it is stopped. */
async function load(names: string[], { signal, progress }: AlignOptions): Promise<Uint8Array<ArrayBuffer>[]> {
  const missing = names.filter((name) => !contents.has(name));
  const total = bytesOf(missing);
  let loaded = 0;
  if (missing.length) progress?.({ step: "download", loaded, total });
  for (const name of missing) {
    const { url } = file(name);
    const content = fetchCounting(address(url), signal, (bytes) => {
      loaded += bytes;
      progress?.({ step: "download", loaded: Math.min(loaded, total), total });
    });
    contents.set(name, content);
    content.catch(() => contents.delete(name));
  }
  try {
    return await Promise.all(names.map((name) => contents.get(name)!));
  } catch (e) {
    if (signal?.aborted) throw new SupersededError();
    throw new Error(UNAVAILABLE, { cause: e });
  }
}

async function fetchCounting(url: string, signal: AbortSignal | undefined, count: (bytes: number) => void): Promise<Uint8Array<ArrayBuffer>> {
  const response = await fetch(url, { signal });
  if (!response.ok || !response.body) throw new Error(`${url}: ${response.status}`);
  const parts: Uint8Array<ArrayBuffer>[] = [];
  const reader = response.body.getReader();
  for (let next = await reader.read(); !next.done; next = await reader.read()) {
    parts.push(next.value);
    count(next.value.length);
  }
  const packed = new Blob(parts);
  void keep(url, packed);
  const [first, second] = new Uint8Array(await packed.slice(0, 2).arrayBuffer());
  // Some servers have the browser unpack such files itself.
  if (first !== 0x1f || second !== 0x8b) return new Uint8Array(await packed.arrayBuffer());
  const plain = packed.stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(plain).arrayBuffer());
}

/** For the next time, also without a connection. */
async function keep(url: string, content: Blob): Promise<void> {
  const worker = (await navigator.serviceWorker?.ready)?.active;
  worker?.postMessage({ keep: url, content });
}

export class TextAligner {
  #worker: Worker | undefined;
  /** Data that the worker has. */
  #sent = new Set<string>();
  #modules: Promise<[WebAssembly.Module, WebAssembly.Module, string]> | undefined;
  /** Ends when no alignment is going on. */
  #last: Promise<unknown> = Promise.resolve();

  /** `job` gives the engine's `alignJob` for a part of a recording. */
  constructor(private job: (id: number, from: number, to: number) => Promise<Float64Array>) {}

  /** One after the other. */
  align(id: number, from: number, to: number, text: string, options: AlignOptions = {}): Promise<AlignedText> {
    const { signal } = options;
    const run = async () => {
      if (signal?.aborted) throw new SupersededError();
      return this.#align(id, from, to, text, options);
    };
    const result = this.#last.then(run);
    this.#last = result.catch(() => {});
    if (!signal) return result;
    // One that waits for another need not wait to be stopped.
    return Promise.race([result, new Promise<never>((_, reject) => signal.addEventListener("abort", () => reject(new SupersededError()), { once: true }))]);
  }

  async #align(id: number, from: number, to: number, text: string, options: AlignOptions): Promise<AlignedText> {
    const { language = STANDARD_LANGUAGE, separateSilence, into, progress, signal } = options;
    // Before anything is loaded, so that the reason comes at once.
    if (!text.trim()) throw new Error("There is no text to align.");
    const dictionaries = [dictionaryOf(language)];
    const job = await this.job(id, from, to);
    for (;;) {
      const names = needed(dictionaries);
      const loaded = await load(names, options);
      await this.#start(names, loaded);
      if (signal?.aborted) throw new SupersededError();
      progress?.({ step: "align" });
      const reply = await this.#work({ job, text, language, separateSilence, into }, signal);
      if ("missing" in reply && !dictionaries.includes(reply.missing)) {
        dictionaries.push(reply.missing);
        continue;
      }
      if ("result" in reply) {
        const { alignment, grid } = reply.result;
        const tier = (name: string, intervals: IntervalTier["intervals"]): IntervalTier => ({ type: "intervals", name, intervals });
        return { words: tier("word", alignment.words), phones: tier("phon", alignment.phones), sounding: alignment.sounding, grid };
      }
      if ("error" in reply) throw new Error(reply.error);
      this.stop();
      throw new Error(CRASHED, { cause: "crash" in reply ? reply.crash : reply.missing });
    }
  }

  /** Starts the worker unless it runs, and gives it the data that it does not have. */
  async #start(names: string[], loaded: Uint8Array<ArrayBuffer>[]): Promise<void> {
    const content = (name: string) => loaded[names.indexOf(name)]!;
    this.#modules ??= Promise.all([
      WebAssembly.compile(content("parla_align.wasm")),
      WebAssembly.compile(content("espeak.wasm")),
      URL.createObjectURL(new Blob([content("align.worker.js")], { type: "text/javascript" })),
    ]);
    const [aligner, synthesiser, program] = await this.#modules;
    if (!this.#worker) {
      this.#worker = new Worker(program, { type: "module" });
      this.#post({ aligner, synthesiser });
    }
    for (const name of names.filter((n) => n.endsWith(".data") && !this.#sent.has(n))) {
      this.#post({ name, data: content(name) });
      this.#sent.add(name);
    }
  }

  #post(request: Request): void {
    this.#worker!.postMessage(request);
  }

  #work(work: Work, signal: AbortSignal | undefined): Promise<Reply> {
    return new Promise((resolve, reject) => {
      const worker = this.#worker!;
      const abort = () => {
        this.stop();
        reject(new SupersededError());
      };
      signal?.addEventListener("abort", abort, { once: true });
      const end = (reply: Reply) => {
        signal?.removeEventListener("abort", abort);
        resolve(reply);
      };
      worker.onmessage = (e: MessageEvent<Reply>) => end(e.data);
      worker.onerror = (e) => end({ crash: e.message });
      this.#post({ work });
    });
  }

  /** Ends the worker, which holds some memory; the next alignment starts another one. */
  stop(): void {
    this.#worker?.terminate();
    this.#worker = undefined;
    this.#sent.clear();
  }
}
