// Choosing, dropping, remembering and opening folders and zips.
import { directoryFolder, looseFolder, permit, permitted, writeInto } from "./disk";
import { FolderError, type Remembered, type SessionFolder, type Written } from "./types";
import { download } from "./web";
import { zipFolder } from "./zip";

export * from "./types";
export { sessionAddress } from "./web";
export { resultsName } from "./paths";
export { permit, permitted } from "./disk";

/** An open folder with what must be kept to open it again. */
export interface Opened {
  folder: SessionFolder;
  remembered: Remembered;
}

type Picker = (options: { mode: "read" | "readwrite"; id?: string }) => Promise<FileSystemDirectoryHandle>;
const picker = () => (globalThis as { showDirectoryPicker?: Picker }).showDirectoryPicker?.bind(globalThis);
/** Whether results can be written into the person's folder. */
export const canWrite = () => picker() !== undefined;

async function choose(mode: "read" | "readwrite"): Promise<FileSystemDirectoryHandle | null> {
  try {
    return await picker()!({ mode, id: "sessions" });
  } catch (e) {
    if (e instanceof DOMException && e.name === "AbortError") return null;
    throw e;
  }
}

const fromHandle = (handle: FileSystemDirectoryHandle): Opened => ({ folder: directoryFolder(handle), remembered: { source: "directory", name: handle.name, handle } });
const fromFiles = (files: { path: string; blob: Blob }[]): Opened => {
  const folder = looseFolder(files);
  return { folder, remembered: { source: "files", name: folder.name, files } };
};
const fromZip = async (blob: Blob, name: string, url?: string): Promise<Opened> => {
  const folder = await zipFolder(blob, name, url);
  return { folder, remembered: { source: "zip", name, blob, url } };
};

const isZip = (name: string) => /\.zip$/i.test(name);

function input(set: (el: HTMLInputElement) => void): Promise<File[] | null> {
  return new Promise((resolve) => {
    const el = document.createElement("input");
    el.type = "file";
    set(el);
    el.onchange = () => resolve(el.files?.length ? [...el.files] : null);
    el.oncancel = () => resolve(null);
    el.click();
  });
}

/** Asks for a folder; null if the person changes their mind. */
export async function pickFolder(): Promise<Opened | null> {
  if (picker()) {
    const handle = await choose("read");
    return handle && fromHandle(handle);
  }
  const files = await input((el) => {
    el.webkitdirectory = true;
    el.multiple = true;
  });
  return files && fromFiles(files.map((f) => ({ path: f.webkitRelativePath || f.name, blob: f })));
}

/** Asks for a zip, or for the files of a session where folders cannot be chosen (phones). */
export async function pickFiles(): Promise<Opened | null> {
  const files = await input((el) => {
    el.multiple = true;
  });
  return files && chosen(files);
}
async function chosen(files: File[]): Promise<Opened> {
  if (files.length === 1 && isZip(files[0]!.name)) return fromZip(files[0]!, files[0]!.name);
  return fromFiles(files.map((f) => ({ path: f.name, blob: f })));
}

type Item = DataTransferItem & { getAsFileSystemHandle?(): Promise<FileSystemHandle | null> };

/** What was dropped. Call it while the event is handled: the browser takes the entries away afterwards. */
export async function dropped(t: DataTransfer): Promise<Opened | null> {
  const items = [...t.items].filter((i) => i.kind === "file") as Item[];
  const files = [...t.files];
  const entries = items.map((i) => i.webkitGetAsEntry?.() ?? null);
  if (items.length === 1 && entries[0]?.isDirectory && items[0]!.getAsFileSystemHandle) {
    const handle = await items[0]!.getAsFileSystemHandle().catch(() => null);
    if (handle?.kind === "directory") return fromHandle(handle as FileSystemDirectoryHandle);
  }
  if (entries.some((e) => e?.isDirectory)) return fromFiles((await Promise.all(entries.map((e) => (e ? walk(e, "") : [])))).flat());
  return files.length ? chosen(files) : null;
}

async function walk(entry: FileSystemEntry, at: string): Promise<{ path: string; blob: Blob }[]> {
  const path = at + entry.name;
  if (entry.isFile) return [{ path, blob: await new Promise<File>((yes, no) => (entry as FileSystemFileEntry).file(yes, no)) }];
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  const children: FileSystemEntry[] = [];
  // A reader gives at most 100 entries at a time.
  for (;;) {
    const some = await new Promise<FileSystemEntry[]>((yes, no) => reader.readEntries(yes, no));
    if (!some.length) break;
    children.push(...some);
  }
  return (await Promise.all(children.map((c) => walk(c, `${path}/`)))).flat();
}

/** A zip from an address; relative addresses are on this site. */
export async function fromWeb(address: string, onProgress: (got: number, total: number | null) => void, signal?: AbortSignal): Promise<Opened> {
  return fromZip(await download(address, onProgress, signal), address, new URL(address, location.href).href);
}

/** Whether `reopen` needs a click, because the browser will ask for permission. */
export const needsClick = async (r: Remembered) => r.source === "directory" && !(await permitted(r.handle));

export async function reopen(r: Remembered): Promise<Opened> {
  if (r.source === "files") return { folder: looseFolder(r.files, r.name), remembered: r };
  if (r.source === "zip") return { folder: await zipFolder(r.blob, r.name, r.url), remembered: r };
  if (!(await permit(r.handle))) throw new FolderError(`The browser was not allowed to read "${r.name}".`);
  return fromHandle(r.handle);
}

/** Copies all files into a new folder that the person chooses the place for, and opens the copy. null: they changed their mind. */
export async function saveCopy(folder: SessionFolder, onProgress: (fraction: number) => void): Promise<{ opened: Opened; result: Written } | null> {
  const parent = await choose("readwrite");
  return parent && copyInto(parent, folder, onProgress);
}
export async function copyInto(parent: FileSystemDirectoryHandle, folder: SessionFolder, onProgress: (fraction: number) => void): Promise<{ opened: Opened; result: Written }> {
  const list = await folder.list();
  // A folder that wraps everything is left out: the new folder takes its place.
  const top = list[0]?.path.split("/")[0];
  const wrapped = list.length > 0 && list.every((f) => f.path.startsWith(`${top}/`));
  const files = [];
  for (const f of list) files.push({ path: wrapped ? f.path.slice(top!.length + 1) : f.path, bytes: await folder.read(f.path) });
  const result = await writeInto(parent, files, onProgress, folder.name);
  return { opened: fromHandle(await parent.getDirectoryHandle(result.folder)), result };
}
