// Aligning an English text by the method of the Montreal Forced Aligner, for the interface. The files are loaded at the first use,
// with progress, and kept for use without a connection. Everything is computed in one worker, which can be stopped.
import { FILES as ALIGN_FILES } from "../align/pkg/files";
import { type DownloadProgress, Downloads } from "../downloads";
import { type IntervalTier, SupersededError } from "../types";
import type { Alignment, Work } from "./aligner";
import { FILES } from "./pkg/files";
import type { Reply, Request } from "./worker";

export interface MfaOptions {
  progress?(progress: MfaProgress): void;
  /** Stops at once, also while files are loading; the promise is rejected with a `SupersededError`. */
  signal?: AbortSignal;
}

/** There is no result for this text and this sound, for instance because the recording is too short for the text. The message is meant
 * for the user. Praat's method (../align) gives a result in more cases. Other errors come from loading or from the program. */
export class NoAlignment extends Error {}

/** Bytes to load, only the first time; then the computation, which takes about a hundredth of the duration. */
export type MfaProgress = DownloadProgress | { step: "align" };

export interface MfaAlignedText {
  /** From `from` to `to` without gaps, in the time of the recording. Silences are intervals without a label. The words have the
   * labels of the text; one that stands alone and is not said, such as a dash, is added to the word before it. */
  words: IntervalTier;
  /** In the ARPABET, with the stress of vowels: "HH AH0 L OW1". "spn" is noise. */
  phones: IntervalTier;
  /** From the first word to the end of the last. */
  sounding: { from: number; to: number };
  /** Words that MFA's dictionary does not have, as they are in `words`. MFA itself would give them no phones. Here they have those
   * that eSpeak would say. */
  unknown: { start: number; end: number; text: string }[];
  /** Logarithm of the likelihood of a frame. In clear recordings about -47 (-54 to -42) with the right text and about -57 with
   * another; noise lowers it too. */
  likelihood: number;
}

/** The languages that this method has a model for, as in `ALIGN_LANGUAGES`. */
export const MFA_LANGUAGES: readonly string[] = ["gmw/en-US"];

const PROGRAM = "parla_mfa.wasm";
const WORKER = "mfa.worker.js";
const MODEL = "model.data";
const DICTIONARY = "dictionary.data";
/** Shared with Praat's aligner. */
const SYNTHESISER = "espeak.wasm";
const VOICE = ["common.data", "en.data"];
const NEEDED = [PROGRAM, WORKER, MODEL, DICTIONARY, SYNTHESISER, ...VOICE];

const UNAVAILABLE = "The files for aligning a text could not be loaded. Check the connection and try again.";
const CRASHED = "The alignment stopped, because the recording is too long for the memory of this page or because of an error in the program. You can go on working.";

const downloads = new Downloads({ ...ALIGN_FILES, ...FILES }, UNAVAILABLE);

/** Bytes that it still has to load; 0 if everything is there, also from an earlier visit. */
export const mfaDownload = (): Promise<number> => downloads.missing(NEEDED);

export class MfaAligner {
  #worker: Worker | undefined;
  /** Ends when no alignment is going on. */
  #last: Promise<unknown> = Promise.resolve();

  /** `job` gives the engine's `transcribeJob` for a part of a recording: samples at 16 kHz. */
  constructor(private job: (id: number, from: number, to: number) => Promise<Float32Array<ArrayBuffer>>) {}

  /** One after the other. `to` is not after the end of the recording. */
  align(id: number, from: number, to: number, text: string, options: MfaOptions = {}): Promise<MfaAlignedText> {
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

  /** Loads and starts everything ahead. If it fails, `align` says so. */
  async prepare(): Promise<void> {
    await downloads.load(NEEDED);
    const started = this.#last.then(() => this.#start());
    this.#last = started.catch(() => {});
    await started;
  }

  async #align(id: number, from: number, to: number, text: string, options: MfaOptions): Promise<MfaAlignedText> {
    const { progress, signal } = options;
    // Before anything is loaded, so that the reason comes at once.
    if (!text.trim()) throw new NoAlignment("There is no text to align.");
    if (!(to > from)) throw new NoAlignment("There is no sound here.");
    const samples = await this.job(id, from, to);
    await downloads.load(NEEDED, options);
    const worker = await this.#start();
    if (signal?.aborted) throw new SupersededError();
    progress?.({ step: "align" });
    const reply = await this.#work(worker, { samples, from, to, text }, signal);
    if ("crash" in reply) {
      this.stop();
      throw new Error(CRASHED, { cause: reply.crash });
    }
    if ("error" in reply) throw new NoAlignment(reply.error);
    const { words, phones, ...rest } = reply.alignment as Alignment;
    return { words: { type: "intervals", name: "word", intervals: words }, phones: { type: "intervals", name: "phon", intervals: phones }, ...rest };
  }

  async #start(): Promise<Worker> {
    if (this.#worker) return this.#worker;
    const compiled = (name: string) => downloads.content(name).then((m) => WebAssembly.compile(m));
    const [program, script, model, dictionary, synthesiser, ...voice] = await Promise.all([
      compiled(PROGRAM),
      downloads.content(WORKER),
      downloads.content(MODEL),
      downloads.content(DICTIONARY),
      compiled(SYNTHESISER),
      ...VOICE.map((name) => downloads.content(name)),
    ]);
    const url = URL.createObjectURL(new Blob([script], { type: "text/javascript" }));
    const worker = new Worker(url, { type: "module" });
    worker.postMessage({ program, model, dictionary, synthesiser, voice } satisfies Request, [model.buffer, dictionary.buffer]);
    this.#worker = worker;
    return worker;
  }

  #work(worker: Worker, work: Work & { samples: Float32Array<ArrayBuffer> }, signal: AbortSignal | undefined): Promise<Reply> {
    return new Promise((resolve, reject) => {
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
      worker.postMessage({ work } satisfies Request, [work.samples.buffer]);
    });
  }

  /** Ends the worker, which holds some memory; the next alignment starts another one. */
  stop(): void {
    this.#worker?.terminate();
    this.#worker = undefined;
  }
}
