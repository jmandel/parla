// Files that are loaded at their first use, with progress, and kept for use without a connection (src/offline/service-worker.js).
import { address } from "./host";
import { SupersededError } from "./types";

export interface DownloadProgress {
  step: "download";
  /** Bytes, as they are sent. */
  loaded: number;
  total: number;
}

export interface DownloadOptions {
  progress?(progress: DownloadProgress): void;
  /** Files that were complete stay. */
  signal?: AbortSignal;
}

type Files = Record<string, { url: string; bytes: number } | undefined>;

export class Downloads {
  /** As they were sent, which takes less memory. */
  #packed = new Map<string, Promise<Blob>>();
  /** Bytes that have arrived, of files that are still being loaded. */
  #arrived = new Map<string, number>();
  #listeners = new Set<() => void>();

  /** `unavailable` is what to tell the user if loading fails. */
  constructor(
    private files: Files,
    private unavailable: string,
  ) {}

  #file(name: string): { url: string; bytes: number } {
    const known = this.files[name];
    if (!known) throw new Error(`The language data "${name.replace(".data", "")}" are not available here.`);
    return known;
  }

  #bytesOf(names: string[]): number {
    return names.reduce((sum, name) => sum + this.#file(name).bytes, 0);
  }

  /** Bytes that still have to be loaded; 0 if everything is there, also from an earlier visit. */
  async missing(names: string[]): Promise<number> {
    const missing = names.filter((name) => !this.#packed.has(name));
    const kept = await Promise.all(missing.map((name) => isKept(this.#file(name).url)));
    return this.#bytesOf(missing.filter((_, i) => !kept[i]));
  }

  /** Several can wait for the same files, such as one that loads them ahead and one that needs them; each hears of the progress. */
  async load(names: string[], { signal, progress }: DownloadOptions = {}): Promise<void> {
    for (const name of names.filter((n) => !this.#packed.has(n))) {
      this.#arrived.set(name, 0);
      const packed = fetchCounting(address(this.#file(name).url), signal, (bytes) => {
        this.#arrived.set(name, this.#arrived.get(name)! + bytes);
        this.#listeners.forEach((f) => f());
      }).finally(() => this.#arrived.delete(name));
      this.#packed.set(name, packed);
      packed.catch(() => this.#packed.delete(name));
    }
    const pending = names.filter((name) => this.#arrived.has(name));
    if (!pending.length) return void (await Promise.all(names.map((name) => this.#packed.get(name)!)).catch((e) => this.#fail(e, signal)));
    const total = this.#bytesOf(pending);
    const report = () => {
      const loaded = pending.reduce((sum, name) => sum + Math.min(this.#arrived.get(name) ?? Infinity, this.#file(name).bytes), 0);
      progress?.({ step: "download", loaded, total });
    };
    report();
    this.#listeners.add(report);
    try {
      const stopped = new Promise<never>((_, reject) => signal?.addEventListener("abort", () => reject(new SupersededError()), { once: true }));
      await Promise.race([Promise.all(names.map((name) => this.#packed.get(name)!)), stopped]);
    } catch (e) {
      this.#fail(e, signal);
    } finally {
      this.#listeners.delete(report);
    }
  }

  #fail(e: unknown, signal: AbortSignal | undefined): never {
    if (signal?.aborted) throw new SupersededError();
    throw new Error(this.unavailable, { cause: e });
  }

  /** Of a file that was loaded. */
  async content(name: string): Promise<Uint8Array<ArrayBuffer>> {
    const packed = await this.#packed.get(name)!;
    const [first, second] = new Uint8Array(await packed.slice(0, 2).arrayBuffer());
    // Some servers have the browser unpack such files itself.
    if (first !== 0x1f || second !== 0x8b) return new Uint8Array(await packed.arrayBuffer());
    const plain = packed.stream().pipeThrough(new DecompressionStream("gzip"));
    return new Uint8Array(await new Response(plain).arrayBuffer());
  }
}

async function isKept(url: string): Promise<boolean> {
  try {
    return (await caches.match(address(url), { ignoreSearch: true })) !== undefined;
  } catch {
    return false; // no service worker or private window
  }
}

async function fetchCounting(url: string, signal: AbortSignal | undefined, count: (bytes: number) => void): Promise<Blob> {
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
  return packed;
}

/** For the next time, also without a connection. */
async function keep(url: string, content: Blob): Promise<void> {
  const worker = (await navigator.serviceWorker?.ready)?.active;
  worker?.postMessage({ keep: url, content });
}
