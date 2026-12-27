// Runs the wasm engine of the Trials page. Bundled by web/scripts/build-trials-wasm.sh.
import init, { Bench, Desk } from "./pkg/praatrs_trials_wasm.js";
import type { OpenFiles, Reply, Request } from "./protocol";

let ready = false;
let desk: Desk | undefined;
let bench: Bench | undefined;

const own = {
  async open(files: OpenFiles): Promise<unknown> {
    desk?.free();
    desk = new Desk();
    const session = desk;
    const total = files.data?.size ?? files.recordings.reduce((sum, r) => sum + r[2].size, 0);
    let done = 0;
    const warnings: string[] = [];
    /** Files that are not needed to go on: the session opens without them. */
    const attempt = (what: string, run: () => void) => {
      try {
        run();
      } catch (e) {
        warnings.push(`${what} was left out: ${(e as Error).message}`);
      }
    };
    if (files.experiment) session.readExperiment(reader(files.experiment));
    if (files.parameters) attempt("wave_viewer_params.mat", () => session.readParameters(reader(files.parameters!)));
    if (files.simulation) attempt("simulated.json", () => session.readSimulation(text(files.simulation!)));
    for (const [trial, file] of files.trials) attempt(`trials/${trial}.mat`, () => session.readTrial(trial, reader(file)));

    const each = (trial: number, expected: number, samples: Float64Array, rate: number) =>
      reply({ recording: { trial, expected, samples, rate } }, [samples.buffer as ArrayBuffer]);
    if (files.data) {
      session.readRecordings(undefined, reader(files.data, (n) => reply({ read: n / total })), each);
    } else {
      const numbers = Object.fromEntries(files.recordings.map(([trial, name]) => [name.replace(/\.[^.]*$/, ""), trial]));
      for (const table of files.tables) attempt("A table", () => session.readTable(text(table), JSON.stringify(numbers)));
      for (const [trial, grid] of files.grids) attempt(`The TextGrid of trial ${trial}`, () => session.readTextGrid(trial, bytes(grid)));
      for (const [trial, name, file] of files.recordings) {
        // By number only: names can give the condition away.
        if (name.endsWith(".mat")) attempt(`Trial ${trial}`, () => session.readRecordings(trial, reader(file), each));
        else attempt(`Trial ${trial}`, () => session.readSound(trial, files.recordings.length, bytes(file), each));
        done += file.size;
        reply({ read: done / total });
      }
    }
    const info = session.finish() as { warnings: string[] };
    return { ...info, warnings: [...info.warnings, ...warnings], settings: session.settings(), vowelsFromFiles: session.vowelsFromFiles() };
  },

  /** Several trials at once: [trial, used, own][] to a list for Desk.addMeasurements. */
  measureAll(list: [number, string, string][]): string {
    return `[${list.map(([trial, used, own]) => bench!.measure(trial, used, own)).join()}]`;
  },
};

// The app is compiled with the types of pages, which lack this.
declare const FileReaderSync: new () => { readAsArrayBuffer(blob: Blob): ArrayBuffer; readAsText(blob: Blob): string };
const files = new FileReaderSync();
const bytes = (blob: Blob) => new Uint8Array(files.readAsArrayBuffer(blob));
const text = (blob: Blob) => files.readAsText(blob);
const reader =
  (blob: Blob, onRead?: (position: number) => void) =>
  (position: number, length: number): Uint8Array => {
    onRead?.(Math.min(position + length, blob.size));
    return position < blob.size ? bytes(blob.slice(position, position + length)) : new Uint8Array();
  };

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  if (!ready) {
    try {
      await init({ module_or_path: data.wasm });
      ready = true;
    } catch (e) {
      reply({ unavailable: String(e) });
      return;
    }
  }
  try {
    bench ??= data.target === "desk" ? undefined : new Bench();
    const target = (data.target === "worker" ? own : data.target === "desk" ? desk : bench) as unknown as Record<string, (...args: unknown[]) => unknown>;
    const value = await target[data.method]!(...data.args);
    reply({ value }, buffers(value));
  } catch (e) {
    // The engine reports failures as plain Errors. Anything else (RuntimeError after a panic or when memory runs out,
    // RangeError on stack overflow) leaves it in an unknown state.
    if (e instanceof Error && e.constructor === Error) reply({ error: e.message });
    else reply({ crash: String(e) });
  }
};

const reply = (message: Reply, transfer: Transferable[] = []) => self.postMessage(message, { transfer });

/** The typed arrays in a result, which are moved instead of copied. */
function buffers(value: unknown, found = new Set<ArrayBuffer>(), depth = 0): ArrayBuffer[] {
  if (ArrayBuffer.isView(value)) found.add(value.buffer as ArrayBuffer);
  else if (typeof value === "object" && value !== null && depth < 5) for (const v of Object.values(value)) buffers(v, found, depth + 1);
  return depth === 0 ? [...found] : [];
}
