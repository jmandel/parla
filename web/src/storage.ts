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
  view: View;
  selection: Range | null;
}

const KEEP = 20;

let database: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  database ??= new Promise((resolve, reject) => {
    const r = indexedDB.open("praatrs", 1);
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
export const saveWork = (work: StoredWork) => transact(["work"], "readwrite", (t) => void t.objectStore("work").put(work));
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

/** Drops the oldest recordings beyond the number that is kept. */
export async function trim(): Promise<void> {
  for (const r of (await listRecents()).slice(KEEP)) await forget(r.key);
}

/** The same audio gets the same key, so opening a file again brings back the work on it. */
export async function audioKey(audio: StoredAudio): Promise<string> {
  if (audio.type === "samples" || !globalThis.crypto?.subtle) return crypto.randomUUID?.() ?? String(Date.now());
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", audio.bytes));
  return Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
}
