// The work on sessions, kept in this browser after each decision, with what is needed to open their folders again.
import type { Remembered, SessionFolder } from "../files";
import { findSessions } from "./engine/folder";
import type { LogEntry } from "./engine/types";
import type { Decision, Step } from "./model";

export interface StoredWork {
  key: string;
  name: string;
  opened: number;
  /** Which session, if the files hold several. */
  session?: string;
  example: boolean;
  trials: number;
  /** Trials that were still to be checked, for the list of recent sessions; null when not known. */
  left: number | null;
  decisions: readonly Decision[];
  future: Decision[];
  /** What happened and cannot be undone: opened, listened, conditions shown, saved. */
  events: LogEntry[];
  heard: number[];
  unblinded: boolean;
  step: Step;
  vowel: string | null;
  trial: number | null;
  visited: number[];
}
export type Recent = Pick<StoredWork, "key" | "name" | "opened" | "trials" | "left">;

const KEEP = 10;
const LAST = "praatrs-trials-open";

let database: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  database ??= new Promise((resolve, reject) => {
    const r = indexedDB.open("praatrs-trials", 1);
    r.onupgradeneeded = () => {
      r.result.createObjectStore("folders");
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

export const loadFolder = (key: string) => transact<Remembered | undefined>(["folders"], "readonly", (t) => t.objectStore("folders").get(key));
export const saveFolder = (key: string, r: Remembered) => transact(["folders"], "readwrite", (t) => void t.objectStore("folders").put(r, key));
const LEFT = "praatrs-trials-left";
/** For the moment in which the page closes: this storage writes before the page is gone, the database may not. */
export function saveLeaving(w: StoredWork): void {
  try {
    localStorage.setItem(LEFT, JSON.stringify(w));
  } catch {
    // Too much for it; the database has all but the last step.
  }
}
function leaving(key: string): StoredWork | undefined {
  try {
    const w = JSON.parse(localStorage.getItem(LEFT) ?? "null") as StoredWork | null;
    return w?.key === key ? w : undefined;
  } catch {
    return undefined;
  }
}
export async function loadWork(key: string): Promise<StoredWork | undefined> {
  const saved = await transact<StoredWork | undefined>(["work"], "readonly", (t) => t.objectStore("work").get(key));
  const last = leaving(key);
  return last && last.opened > (saved?.opened ?? 0) ? last : saved;
}
export const saveWork = (w: StoredWork) => transact(["work"], "readwrite", (t) => void t.objectStore("work").put(w));
export const forget = (key: string) =>
  transact(["folders", "work"], "readwrite", (t) => {
    t.objectStore("folders").delete(key);
    t.objectStore("work").delete(key);
  });

const allWork = async () =>
  (await transact<StoredWork[]>(["work"], "readonly", (t) => t.objectStore("work").getAll())).sort((a, b) => b.opened - a.opened);

/** Most recently opened first. */
export const listRecents = async (): Promise<Recent[]> => (await allWork()).map(({ key, name, opened, trials, left }) => ({ key, name, opened, trials, left }));
export const storedExample = async (): Promise<string | undefined> => (await allWork()).find((w) => w.example)?.key;

export async function trim(): Promise<void> {
  for (const r of (await listRecents()).slice(KEEP)) await forget(r.key);
}

/** The session that opens again with the page. */
export const lastOpen = (): string | null => {
  try {
    return localStorage.getItem(LAST);
  } catch {
    return null;
  }
};
export const setLastOpen = (key: string | null): void => {
  try {
    if (key) localStorage.setItem(LAST, key);
    else localStorage.removeItem(LAST);
  } catch {
    // Without storage the page starts empty each time.
  }
};

const END = 1 << 20;
const RECORDINGS = /(^|\/)(expt|data)\.mat$|(^|\/)temp_trials\/[^/]+\.mat$|\.wav$/i;

/** The same recordings get the same key from any source, so opening a session again brings back the work on it. */
export async function sessionKey(folder: SessionFolder, session?: string): Promise<string> {
  const hex = async (b: BufferSource) => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", b)), (x) => x.toString(16).padStart(2, "0")).join("");
  const list = await folder.list();
  const home = session ?? findSessions(list.map((f) => f.path))[0] ?? "";
  const inside = list.filter((f) => RECORDINGS.test(f.path) && (home === "" || f.path.startsWith(`${home}/`)));
  const parts = await Promise.all(
    inside.map(async (f) => {
      const ends = await Promise.all([folder.read(f.path, { from: 0, to: END }), folder.read(f.path, { from: Math.max(0, f.size - END), to: f.size })]);
      return [f.path.slice(home ? home.length + 1 : 0), f.size, await hex(await new Blob(ends).arrayBuffer())] as const;
    }),
  );
  return hex(new TextEncoder().encode(JSON.stringify(parts.sort((a, b) => (a[0] < b[0] ? -1 : 1)))));
}
