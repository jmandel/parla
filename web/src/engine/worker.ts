// Runs the wasm engine. Bundled by web/scripts/build-wasm.sh.
import initDecoders, { decode } from "./pkg/praatrs_decode.js";
import init, { Engine } from "./pkg/praatrs_wasm.js";
import type { Reply, Request } from "./protocol";

let engine: Engine | undefined;

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  const { method, args, decoders } = data;
  try {
    if (!engine) {
      await init({ module_or_path: data.engine });
      engine = new Engine();
    }
    // Again and again gives the same instance.
    if (decoders) await initDecoders({ module_or_path: decoders });
  } catch (e) {
    reply({ unavailable: String(e) });
    return;
  }
  const start = performance.now();
  try {
    const value = decoders ? openCompressed(engine, args as [number, ArrayBuffer]) : call(engine, method, args);
    reply({ value, ms: performance.now() - start }, buffers(value));
  } catch (e) {
    // The engine reports failures as plain Errors. Anything else (RuntimeError after a panic or when
    // memory runs out, RangeError on stack overflow) leaves it in an unknown state.
    if (e instanceof Error && e.constructor === Error) reply({ error: e.message });
    else reply({ crash: String(e) });
  }
};

const reply = (message: Reply, transfer: Transferable[] = []) => self.postMessage(message, { transfer });

function call(engine: Engine, method: Request["method"], args: unknown[]): unknown {
  const run = (engine as unknown as Record<string, (...args: unknown[]) => unknown>)[method]!;
  return run.apply(
    engine,
    args.map((arg) => (arg instanceof ArrayBuffer ? new Uint8Array(arg) : arg)),
  );
}

function openCompressed(engine: Engine, [id, bytes]: [number, ArrayBuffer]): unknown {
  const [xmin, xmax, nx, dx, x1, samples] = decode(new Uint8Array(bytes));
  return engine.openExact(id, { xmin, xmax, nx, dx, x1 }, samples);
}

/** The typed arrays directly inside a result, which are moved instead of copied. */
function buffers(value: unknown): Transferable[] {
  if (ArrayBuffer.isView(value)) return [value.buffer as ArrayBuffer];
  if (typeof value !== "object" || value === null) return [];
  return Object.values(value)
    .filter((v) => ArrayBuffer.isView(v))
    .map((v) => v.buffer as ArrayBuffer);
}
