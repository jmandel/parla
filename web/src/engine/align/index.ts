// Aligning a text, for the interface. The files are loaded at the first use, with progress, and kept for use without a
// connection (src/offline/service-worker.js). Everything is computed in one worker, which can be stopped.
import { type DownloadProgress, Downloads } from "../downloads";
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
export type AlignProgress = DownloadProgress | { step: "align" };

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

const UNAVAILABLE = "The files for aligning a text could not be loaded. Check the connection and try again.";
const CRASHED = "The alignment stopped, because the recording is too long for the memory of this page or because of an error in the program. You can go on working.";

const downloads = new Downloads(FILES, UNAVAILABLE);

function dictionaryOf(code: string): string {
  const language = LANGUAGES.find((l) => l.code === code);
  if (!language) throw new Error("This language is not available.");
  return language.dictionary;
}

/** Bytes that aligning in this language still has to load; 0 if everything is there, also from an earlier visit. */
export async function alignDownload(language = STANDARD_LANGUAGE): Promise<number> {
  return downloads.missing(needed([dictionaryOf(language)]));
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

  /** Loads everything ahead. If it fails, `align` says so. */
  prepare = (language = STANDARD_LANGUAGE): Promise<void> => downloads.load(needed([dictionaryOf(language)]));

  async #align(id: number, from: number, to: number, text: string, options: AlignOptions): Promise<AlignedText> {
    const { language = STANDARD_LANGUAGE, separateSilence, into, progress, signal } = options;
    // Before anything is loaded, so that the reason comes at once.
    if (!text.trim()) throw new Error("There is no text to align.");
    const dictionaries = [dictionaryOf(language)];
    const job = await this.job(id, from, to);
    for (;;) {
      const names = needed(dictionaries);
      await downloads.load(names, options);
      await this.#start(names);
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
  async #start(names: string[]): Promise<void> {
    this.#modules ??= Promise.all([
      downloads.content("parla_align.wasm").then((m) => WebAssembly.compile(m)),
      downloads.content("espeak.wasm").then((m) => WebAssembly.compile(m)),
      downloads.content("align.worker.js").then((p) => URL.createObjectURL(new Blob([p], { type: "text/javascript" }))),
    ]);
    const [aligner, synthesiser, program] = await this.#modules;
    const missing = names.filter((n) => n.endsWith(".data") && !this.#sent.has(n));
    const unsent = await Promise.all(missing.map(async (name) => ({ name, data: await downloads.content(name) })));
    if (!this.#worker) {
      this.#worker = new Worker(program, { type: "module" });
      this.#post({ aligner, synthesiser });
    }
    for (const { name, data } of unsent) {
      this.#post({ name, data });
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
