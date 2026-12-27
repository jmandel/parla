import decodersUrl from "./pkg/parla_decode_bg.wasm" with { type: "file" };
import engineUrl from "./pkg/parla_wasm_bg.wasm" with { type: "file" };
import workerUrl from "./pkg/worker.bundle.js" with { type: "file" };
import type { Method, Reply, Request } from "./protocol";
import { type Axis, type EditSources, type EditStep, SupersededError, type TimeChange } from "./types";

/** How to open a recording in a worker that does not know it. */
export type Recipe = { id: number } & (
  | { bytes: Blob; compressed: boolean }
  | { channels: Blob[]; sampleRate: number }
  /** Made by the engine: 64-bit samples, one channel after the other. */
  | { samples: Blob; axis: Axis }
  | { edited: Edited }
  | { of: Recipe; channel: number }
);

/** A recording after some steps on the sound. */
export interface Edited {
  opened: Recipe;
  /** The opened recording should not be in memory beside the result. */
  large: boolean;
  steps: EditStep[];
  sources: EditSources;
  /** The recordings that the sources name. */
  files: Map<number, Recipe>;
  /** The result, if it took long and another worker has made it. */
  exact?: { axis: Axis; samples: Blob; changes: TimeChange[][] };
}

export interface CallOptions {
  transfer?: Transferable[];
  /** The recording that the call needs. */
  id?: number;
  /** The same for a recording that is not known to be good yet. */
  recipe?: Recipe;
  /** A newer call with the same key replaces this one while it waits. */
  key?: string;
  /** Lower goes first; 0 if not given. */
  priority?: number;
  /** The call opens a file that needs the decoders. */
  compressed?: boolean;
}

interface Call extends CallOptions {
  method: Method;
  args: unknown[];
  resolve: (result: { value: any; ms: number }) => void;
  reject: (error: Error) => void;
}

/** What a worker did, for the benchmark. Times are of `performance.now()` in the page. */
export interface Trace {
  worker: string;
  what: string;
  start: number;
  end: number;
}

/** Methods whose first argument is the number of a new recording. */
const OPENING: Method[] = ["open", "openSamples", "openExact", "resynthesise"];

const CRASHED =
  "The analysis stopped, because the recording is too long for the memory of this page or because of an error in the program. You can go on working.";
const UNAVAILABLE = "The analysis engine could not be loaded. Check the connection and reload the page. It needs Chrome or Edge 110, Firefox 115, Safari 16.4, or later.";

/** One compiled module for all workers; loaded when first needed, and again if that failed. */
function shared(url: string): () => Promise<WebAssembly.Module> {
  let module: Promise<WebAssembly.Module> | undefined;
  return () => {
    module ??= load(address(url)).catch((e) => {
      module = undefined;
      throw e;
    });
    return module;
  };
}

async function load(url: string): Promise<WebAssembly.Module> {
  try {
    return await WebAssembly.compileStreaming(fetch(url));
  } catch {
    // A server that does not know the type of the file, or a file that is not on a server.
    return WebAssembly.compile(await (await fetch(url)).arrayBuffer());
  }
}

const engineModule = shared(engineUrl);
const decodersModule = shared(decodersUrl);

/**
 * One worker with its queue of calls. The worker starts at the first call, and again after a crash
 * or `stop`; recordings are opened in it when a call first needs them.
 */
export class Host {
  #worker: Worker | undefined;
  #waiting: Call[] = [];
  #running: Call | undefined;
  /** Recordings that the current worker knows. */
  #loaded = new Set<number>();
  /** For each opened recording that was edited, the one result that the worker has. The next one is made from that. */
  #edited = new Map<number, number>();
  /** Ends the wait for a worker that is stopped. */
  #interrupt: (() => void) | undefined;

  /** `recipes` holds the open recordings, `replaced` those that gave way to a newer result of an edit. */
  constructor(
    private readonly recipes: ReadonlyMap<number, Recipe>,
    private readonly name: string,
    private readonly trace?: (t: Trace) => void,
    private readonly replaced: ReadonlySet<number> = new Set(),
  ) {}

  async call<T>(method: Method, args: unknown[], options: CallOptions = {}): Promise<T> {
    return (await this.timed<T>(method, args, options)).value;
  }

  /** As `call`, with the time that it took in the worker. */
  timed<T>(method: Method, args: unknown[], options: CallOptions = {}): Promise<{ value: T; ms: number }> {
    return new Promise((resolve, reject) => {
      const call: Call = { method, args, ...options, resolve, reject };
      const older = call.key === undefined ? -1 : this.#waiting.findIndex((c) => c.key === call.key);
      if (older >= 0) {
        // It keeps the place of the older one, so that a stream of new calls does not wait for ever.
        this.#waiting.splice(older, 1, call)[0]!.reject(new SupersededError());
      } else {
        this.#waiting.push(call);
      }
      void this.#run();
    });
  }

  /** Opens a recording before a call needs it. Whoever opens it as well will hear of errors. */
  async preload(recipe: Recipe): Promise<void> {
    await this.call("forget", [0], { recipe }).catch(() => {});
  }

  /** Forgets a closed recording. */
  async close(id: number): Promise<void> {
    if (this.#running || this.#loaded.has(id)) await this.call("close", [id]);
  }

  /** Whether it has a worker, which may take memory. */
  get started(): boolean {
    return this.#worker !== undefined;
  }

  /** Ends the worker. The call that was running is rejected; those that wait run in a new worker. */
  stop(): void {
    this.#worker?.terminate();
    this.#worker = undefined;
    this.#loaded.clear();
    this.#edited.clear();
    this.#interrupt?.();
  }

  async #run(): Promise<void> {
    // Calls made together are put in order before the first one starts.
    await null;
    if (this.#running) return;
    while ((this.#running = this.#next())) {
      const call = this.#running;
      try {
        const recipe = call.recipe ?? (call.id === undefined ? undefined : this.recipes.get(call.id));
        if (!recipe && call.id !== undefined && this.replaced.has(call.id)) throw new SupersededError();
        if (recipe) await this.#load(recipe).catch(noRoom);
        call.resolve(await this.#send(call.method, call.args, call));
      } catch (e) {
        call.reject(e as Error);
      }
      // Whoever waited for this may have a more urgent call than those that wait here.
      if (this.#waiting.length) await tick();
    }
  }

  #next(): Call | undefined {
    const priority = (i: number) => this.#waiting[i]!.priority ?? 0;
    let first = 0;
    for (let i = 1; i < this.#waiting.length; i++) if (priority(i) < priority(first)) first = i;
    return this.#waiting.splice(first, 1)[0];
  }

  async #load(recipe: Recipe): Promise<void> {
    const { id } = recipe;
    if (this.#loaded.has(id)) return;
    if ("bytes" in recipe) {
      const bytes = await recipe.bytes.arrayBuffer();
      await this.#send("open", [id, bytes], { transfer: [bytes], compressed: recipe.compressed });
    } else if ("channels" in recipe) {
      const channels = await Promise.all(recipe.channels.map(async (c) => new Float32Array(await c.arrayBuffer())));
      await this.#send("openSamples", [id, channels, recipe.sampleRate]);
    } else if ("samples" in recipe) {
      const samples = new Float64Array(await recipe.samples.arrayBuffer());
      await this.#send("openExact", [id, recipe.axis, samples], { transfer: [samples.buffer] });
    } else if ("of" in recipe) {
      await this.#load(recipe.of);
      await this.#send("oneChannel", [id, recipe.of.id, recipe.channel]);
      this.#loaded.add(id);
    } else await this.#loadEdited(id, recipe.edited);
  }

  async #loadEdited(id: number, { opened, large, steps, sources, files, exact }: Edited): Promise<void> {
    const earlier = this.#edited.get(opened.id);
    this.#edited.delete(opened.id);
    if (exact) {
      if (earlier !== undefined) await this.#send("close", [earlier]);
      const samples = new Float64Array(await exact.samples.arrayBuffer());
      const args = [id, exact.axis, samples, steps, sources, exact.changes];
      await this.#send("openEdited", args, { transfer: [samples.buffer] });
    } else {
      if (earlier !== undefined) this.#loaded.delete(earlier);
      const closeLater: number[] = [];
      try {
        // It says what it needs, one after the other.
        const edit = async (base?: number, take = false) =>
          (await this.#send("edit", [id, earlier, base, take, steps, sources])).value as number;
        let missing = await edit();
        while (missing !== -1) {
          if (missing === -2) {
            const take = large || !this.#loaded.has(opened.id);
            await this.#load(opened);
            if (take) this.#loaded.delete(opened.id);
            missing = await edit(opened.id, take);
          } else {
            const file = files.get(missing);
            if (!file) throw new Error("The recording to insert is not open.");
            if (!this.#loaded.has(file.id)) closeLater.push(file.id);
            await this.#load(file);
            missing = await edit();
          }
        }
      } finally {
        for (const file of closeLater) await this.#send("close", [file]);
      }
    }
    this.#loaded.add(id);
    this.#edited.set(opened.id, id);
  }

  async #send(
    method: Method,
    args: unknown[],
    { transfer = [], compressed }: CallOptions = {},
  ): Promise<{ value: unknown; ms: number }> {
    let request: Request;
    try {
      const engine = await engineModule();
      request = { engine, method, args, decoders: compressed ? await decodersModule() : undefined };
    } catch (e) {
      throw new Error(UNAVAILABLE, { cause: e });
    }
    const start = performance.now();
    const reply = await this.#post(request, transfer);
    if (this.trace) {
      const what = [method, ...args.filter((a) => typeof a === "string")].join(" ");
      this.trace({ worker: this.name, what, start, end: performance.now() });
    }
    if (reply === "stopped") throw new SupersededError();
    if ("value" in reply) {
      if (OPENING.includes(method)) this.#loaded.add(args[0] as number);
      if (method === "close") {
        this.#loaded.delete(args[0] as number);
        for (const [opened, id] of this.#edited) if (id === args[0]) this.#edited.delete(opened);
      }
      return reply;
    }
    if ("error" in reply) throw new Error(reply.error);
    this.stop();
    if ("crash" in reply) throw new Error(CRASHED, { cause: reply.crash });
    throw new Error(UNAVAILABLE, { cause: reply.unavailable });
  }

  #post(request: Request, transfer: Transferable[]): Promise<Reply | "stopped"> {
    return new Promise((resolve) => {
      this.#interrupt = () => resolve("stopped");
      try {
        const worker = (this.#worker ??= new Worker(address(workerUrl), { type: "module" }));
        worker.onmessage = (e: MessageEvent<Reply>) => resolve(e.data);
        worker.onerror = (e) => resolve({ unavailable: e.message });
        worker.onmessageerror = () => resolve({ crash: "The result could not be sent." });
        worker.postMessage(request, transfer);
      } catch (e) {
        resolve({ unavailable: String(e) });
      }
    });
  }
}

/** The browser keeps large recordings on disk, and says little when that fails. */
function noRoom(e: Error): never {
  if (!(e instanceof DOMException)) throw e;
  throw new Error("The browser has no room for a recording of this length.", { cause: e });
}

/** Lets everything that is ready run first; quicker than a timer. */
function tick(): Promise<void> {
  return new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      resolve();
    };
    port2.postMessage(null);
  });
}

/** The built app has addresses relative to this script; Bun's development server gives paths on the site. */
export function address(url: string): string {
  const onSite = url.startsWith("/") && "document" in globalThis;
  return new URL(url, onSite ? document.baseURI : import.meta.url).href;
}
