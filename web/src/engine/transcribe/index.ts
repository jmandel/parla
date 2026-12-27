// Finding the words of a recording, for the interface. The files are loaded at the first use, with progress, and kept for use
// without a connection. Everything is computed in one worker, which can be stopped.
import { type DownloadProgress, Downloads } from "../downloads";
import { SupersededError } from "../types";
import { FILES } from "./pkg/files";
import type { Reply, Request } from "./worker";

export interface TranscribeOptions {
  /** One of `TRANSCRIBE_LANGUAGES`; "en" if not given. */
  language?: string;
  progress?(progress: TranscribeProgress): void;
  /** Stops at once, also while files are loading; the promise is rejected with a `SupersededError`. */
  signal?: AbortSignal;
}

/** Bytes to load, only the first time; then how much of the part is done, from 0 to 1. */
export type TranscribeProgress = DownloadProgress | { step: "transcribe"; done: number };

export interface HeardWord {
  /** With its punctuation. */
  text: string;
  /** In the time of the recording, in steps of 0.04 s: good enough to divide the text at pauses, not as boundaries. */
  start: number;
  end: number;
  /** False if the recogniser hesitated about it. Of such words a fifth (clear sentences) to a half (conversation) are wrong, of the others 4 to 6%. */
  sure: boolean;
}

export interface Transcript {
  /** Empty if nothing was heard. */
  text: string;
  words: HeardWord[];
}

export const TRANSCRIBE_LANGUAGES: readonly { code: string; name: string }[] = [{ code: "en", name: "English" }];

const STANDARD_LANGUAGE = "en";

const PROGRAM = "parla_transcribe.wasm";
const WORKER = "transcribe.worker.js";
const DETECTOR = "detector.weights";
const weightsOf = (language: string) => `${language}.weights`;

const UNAVAILABLE = "The files for finding the words could not be loaded. Check the connection and try again.";
const CRASHED = "Finding the words stopped, because the recording is too long for the memory of this page or because of an error in the program. You can go on working.";

const downloads = new Downloads(FILES, UNAVAILABLE);

function needed(language: string): string[] {
  if (!TRANSCRIBE_LANGUAGES.some((l) => l.code === language)) throw new Error("This language is not available.");
  return [PROGRAM, WORKER, DETECTOR, weightsOf(language)];
}

/** Bytes that it still has to load; 0 if everything is there, also from an earlier visit. */
export async function transcribeDownload(language = STANDARD_LANGUAGE): Promise<number> {
  return downloads.missing(needed(language));
}

/** The recogniser hesitated about a word below this probability. Chosen on conversations, sentences and noisy ones (parity/speech/certainty.py). */
const SURE = 0.8;

export class Transcriber {
  #worker: Worker | undefined;
  /** Whose weights the worker has. */
  #language = "";
  /** Ends when nothing is being transcribed. */
  #last: Promise<unknown> = Promise.resolve();

  /** `job` gives the engine's `transcribeJob` for a part of a recording. */
  constructor(private job: (id: number, from: number, to: number) => Promise<Float32Array<ArrayBuffer>>) {}

  /** One after the other. */
  transcribe(id: number, from: number, to: number, options: TranscribeOptions = {}): Promise<Transcript> {
    const { signal } = options;
    const run = async () => {
      if (signal?.aborted) throw new SupersededError();
      return this.#transcribe(id, from, to, options);
    };
    const result = this.#last.then(run);
    this.#last = result.catch(() => {});
    if (!signal) return result;
    // One that waits for another need not wait to be stopped.
    return Promise.race([result, new Promise<never>((_, reject) => signal.addEventListener("abort", () => reject(new SupersededError()), { once: true }))]);
  }

  /** Loads and starts everything ahead, for instance while somebody is still speaking. If it fails, `transcribe` says so. */
  async prepare(language = STANDARD_LANGUAGE): Promise<void> {
    // One that is asked to transcribe meanwhile need not wait for this: it shows how the loading goes on.
    await downloads.load(needed(language));
    const started = this.#last.then(() => this.#start(language));
    this.#last = started.catch(() => {});
    await started;
  }

  async #transcribe(id: number, from: number, to: number, options: TranscribeOptions): Promise<Transcript> {
    const { language = STANDARD_LANGUAGE, progress, signal } = options;
    const files = needed(language);
    const samples = await this.job(id, from, to);
    await downloads.load(files, options);
    const worker = await this.#start(language);
    if (signal?.aborted) throw new SupersededError();
    const duration = samples.length / 16000;
    progress?.({ step: "transcribe", done: 0 });
    const reply = await this.#work(worker, { samples, language }, signal, (time) => progress?.({ step: "transcribe", done: Math.min(1, time / duration) }));
    if ("crash" in reply) {
      this.stop();
      throw new Error(CRASHED, { cause: reply.crash });
    }
    const words = reply.words.map(({ text, start, end, probability }) => ({ text, start: from + start, end: from + end, sure: probability >= SURE }));
    return { text: words.map((w) => w.text).join(" "), words };
  }

  /** The worker with the weights of this language. */
  async #start(language: string): Promise<Worker> {
    if (this.#worker && this.#language === language) return this.#worker;
    this.stop();
    const [program, script, detector, weights] = await Promise.all([
      downloads.content(PROGRAM).then((m) => WebAssembly.compile(m)),
      downloads.content(WORKER),
      downloads.content(DETECTOR),
      downloads.content(weightsOf(language)),
    ]);
    const url = URL.createObjectURL(new Blob([script], { type: "text/javascript" }));
    const worker = new Worker(url, { type: "module" });
    worker.postMessage({ program, detector, weights } satisfies Request, [detector.buffer, weights.buffer]);
    this.#worker = worker;
    this.#language = language;
    return worker;
  }

  #work(
    worker: Worker,
    request: Request & { samples: Float32Array<ArrayBuffer> },
    signal: AbortSignal | undefined,
    progress: (time: number) => void,
  ): Promise<Exclude<Reply, { time: number }>> {
    return new Promise((resolve, reject) => {
      const abort = () => {
        this.stop();
        reject(new SupersededError());
      };
      signal?.addEventListener("abort", abort, { once: true });
      const end = (reply: Exclude<Reply, { time: number }>) => {
        signal?.removeEventListener("abort", abort);
        resolve(reply);
      };
      worker.onmessage = ({ data }: MessageEvent<Reply>) => ("time" in data ? progress(data.time) : end(data));
      worker.onerror = (e) => end({ crash: e.message });
      worker.postMessage(request, [request.samples.buffer]);
    });
  }

  /** Ends the worker, which holds about 150 MB; the next use starts another one. */
  stop(): void {
    this.#worker?.terminate();
    this.#worker = undefined;
  }
}
