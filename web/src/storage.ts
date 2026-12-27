// Recordings and the work on them, kept in this browser (IndexedDB). Audio is written once, work after each change.
import type { Doc } from "./doc/doc";
import type { Origin, Recent } from "./store";
import type { Range, View } from "./view/timeline";

export type StoredAudio =
  | { type: "file"; bytes: ArrayBuffer }
  | { type: "samples"; channels: Float32Array[]; sampleRate: number };

export interface StoredWork extends Recent {
  origin?: Origin;
  doc: Doc;
  /** Older versions of the document, the latest at the end, so that Undo works after a reload. */
  past?: Doc[];
  view: View;
  selection: Range | null;
}

const KEEP = 20;

let database: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  database ??= new Promise((resolve, reject) => {
    const r = indexedDB.open("parla", 1);
    r.onupgradeneeded = () => {
      r.result.createObjectStore("audio");
      r.result.createObjectStore("work", { keyPath: "key" });
    };
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
    r.onblocked = () => reject(new Error("Another tab blocks the storage."));
  });
  return database;
}

async function transact<T>(stores: string[], mode: IDBTransactionMode, run: (t: IDBTransaction) => IDBRequest<T> | void): Promise<T> {
  const db = await open();
  return new Promise((resolve, reject) => {
    const t = db.transaction(stores, mode);
    const request = run(t);
    t.oncomplete = () => resolve(request?.result as T);
    t.onerror = t.onabort = () => reject(t.error);
  });
}

export const loadAudio = (key: string) =>
  transact<StoredAudio | undefined>(["audio"], "readonly", (t) => t.objectStore("audio").get(key));
export const loadWork = (key: string) =>
  transact<StoredWork | undefined>(["work"], "readonly", (t) => t.objectStore("work").get(key));
const putWork = (work: StoredWork) => transact(["work"], "readwrite", (t) => void t.objectStore("work").put(work));

/** So many older versions are kept. */
const VERSIONS = 100;
let versions = VERSIONS;

/**
 * Saves the work with its older versions. When the browser has no room, the oldest of these are left out until the rest
 * fits; `full` is called the first time.
 */
export async function saveWork(work: StoredWork, full: () => void = () => {}, put: (w: StoredWork) => Promise<unknown> = putWork): Promise<void> {
  for (;;) {
    const past = versions ? (work.past ?? []).slice(-versions) : [];
    try {
      await put({ ...work, past });
      return;
    } catch (e) {
      if (!past.length || !(e instanceof DOMException) || e.name !== "QuotaExceededError") throw e;
      if (versions === VERSIONS) full();
      versions = Math.floor(past.length / 2);
    }
  }
}
export const forgetLimit = () => {
  versions = VERSIONS;
};
export const saveAudio = (key: string, audio: StoredAudio) =>
  transact(["audio"], "readwrite", (t) => void t.objectStore("audio").put(audio, key));

export const forget = (key: string) =>
  transact(["audio", "work"], "readwrite", (t) => {
    t.objectStore("audio").delete(key);
    t.objectStore("work").delete(key);
  });

/** Most recently opened first. */
export async function listRecents(): Promise<Recent[]> {
  const all = await transact<StoredWork[]>(["work"], "readonly", (t) => t.objectStore("work").getAll());
  return all
    .map(({ key, name, opened, duration }) => ({ key, name, opened, duration }))
    .sort((a, b) => b.opened - a.opened);
}

const sourcesOf = (d: Doc) => Object.values(d.sources ?? {}).flatMap((s) => (s.audio ? [s.audio] : []));

/** Drops the oldest recordings beyond the number that is kept, and audio that no document needs any more. */
export async function trim(): Promise<void> {
  for (const r of (await listRecents()).slice(KEEP)) await forget(r.key);
  const [work, audio] = await Promise.all([
    transact<StoredWork[]>(["work"], "readonly", (t) => t.objectStore("work").getAll()),
    transact<IDBValidKey[]>(["audio"], "readonly", (t) => t.objectStore("audio").getAllKeys()),
  ]);
  const needed = new Set(work.flatMap((w) => [w.key, ...[w.doc, ...(w.past ?? [])].flatMap(sourcesOf)]));
  const spare = audio.filter((key) => !needed.has(String(key)));
  if (spare.length) await transact(["audio"], "readwrite", (t) => spare.forEach((key) => t.objectStore("audio").delete(key)));
}

/** The same audio gets the same key, so opening a file again brings back the work on it. */
export async function audioKey(audio: StoredAudio): Promise<string> {
  if (audio.type === "samples" || !globalThis.crypto?.subtle) return crypto.randomUUID?.() ?? String(Date.now());
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", audio.bytes));
  return Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
}
