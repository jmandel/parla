// Folders on disk: with File System Access, or as a list of files where the browser has no more to offer.
import { freeName, leftOut, resultsName } from "./paths";
import { FolderError, type FolderFile, type NewFile, type SessionFolder, type Written } from "./types";

type Mode = { mode: "read" | "readwrite" };
/** Parts of File System Access that TypeScript does not know yet. */
type Handle = Omit<FileSystemDirectoryHandle, "entries"> & {
  entries(): AsyncIterableIterator<[string, FileSystemHandle]>;
  queryPermission?(m: Mode): Promise<PermissionState>;
  requestPermission?(m: Mode): Promise<PermissionState>;
};

const MOST_FILES = 100_000;

/** Whether the folder may be used without a question to the person. */
export const permitted = async (h: FileSystemDirectoryHandle, mode: "read" | "readwrite" = "read") =>
  ((await (h as Handle).queryPermission?.({ mode })) ?? "granted") === "granted";
/** Shows the browser's question if needed; only works on a click or key. */
export const permit = async (h: FileSystemDirectoryHandle, mode: "read" | "readwrite" = "read") =>
  (await permitted(h, mode)) || (await (h as Handle).requestPermission?.({ mode })) === "granted";

export function directoryFolder(handle: FileSystemDirectoryHandle): SessionFolder {
  const known = new Map<string, FileSystemFileHandle>();

  async function find(path: string): Promise<FileSystemFileHandle> {
    const had = known.get(path);
    if (had) return had;
    const parts = path.split("/");
    let d = handle;
    for (const p of parts.slice(0, -1)) d = await d.getDirectoryHandle(p);
    return d.getFileHandle(parts.at(-1)!);
  }

  return {
    name: handle.name,
    source: "directory",
    async list() {
      const all: FolderFile[] = [];
      const walk = async (d: FileSystemDirectoryHandle, at: string): Promise<void> => {
        const files: Promise<void>[] = [];
        const folders: Promise<void>[] = [];
        for await (const [name, h] of (d as Handle).entries()) {
          const path = at + name;
          if (leftOut(h.kind === "directory" ? `${path}/x` : path)) continue;
          if (h.kind === "directory") folders.push(walk(h as FileSystemDirectoryHandle, `${path}/`));
          else {
            if (known.size > MOST_FILES) throw new FolderError(`This folder holds more than ${MOST_FILES} files. Choose the folder of one session or study.`);
            known.set(path, h as FileSystemFileHandle);
            files.push((h as FileSystemFileHandle).getFile().then((f) => void all.push({ path, size: f.size })));
          }
        }
        await Promise.all([...files, ...folders]);
      };
      known.clear();
      await walk(handle, "");
      return all.sort((a, b) => (a.path < b.path ? -1 : 1));
    },
    async read(path, range) {
      let file: File;
      try {
        file = await (await find(path)).getFile();
      } catch (e) {
        throw reading(path, e);
      }
      return range ? file.slice(range.from, range.to) : file;
    },
    async write(files, onProgress, inside = "") {
      if (!(await permit(handle, "readwrite"))) throw new FolderError("The browser was not allowed to write into this folder. Nothing was written. Save as a zip instead, or try again.");
      let place = handle;
      for (const name of inside.split("/").filter(Boolean)) place = await place.getDirectoryHandle(name);
      return writeInto(place, files, onProgress);
    },
  };
}

const reading = (path: string, e: unknown) =>
  new FolderError(
    e instanceof DOMException && e.name === "NotFoundError"
      ? `"${path}" is no longer in the folder.`
      : `"${path}" cannot be read: ${e instanceof Error ? e.message : String(e)}`,
  );

/** Writes into a new folder inside `parent`. */
export async function writeInto(parent: FileSystemDirectoryHandle, files: readonly NewFile[], onProgress?: (fraction: number) => void, base = resultsName()): Promise<Written> {
  const names: string[] = [];
  for await (const [name] of (parent as Handle).entries()) names.push(name);
  const folder = freeName(base, names);
  const written: string[] = [];
  const folders = new Map<string, FileSystemDirectoryHandle>();
  const at = async (path: string): Promise<FileSystemDirectoryHandle> => {
    const had = folders.get(path);
    if (had) return had;
    const cut = path.lastIndexOf("/");
    const made = path === "" ? await parent.getDirectoryHandle(folder, { create: true }) : await (await at(path.slice(0, Math.max(0, cut)))).getDirectoryHandle(path.slice(cut + 1), { create: true });
    folders.set(path, made);
    return made;
  };
  for (const f of files) {
    try {
      const cut = f.path.lastIndexOf("/");
      const handle = await (await at(f.path.slice(0, Math.max(0, cut)))).getFileHandle(f.path.slice(cut + 1), { create: true });
      const out = await handle.createWritable();
      try {
        await out.write(f.bytes as Blob | Uint8Array<ArrayBuffer>);
        // Only now does the file get its content, all at once.
        await out.close();
      } catch (e) {
        await out.abort().catch(() => {});
        throw e;
      }
      const size = f.bytes instanceof Blob ? f.bytes.size : f.bytes.byteLength;
      const got = (await handle.getFile()).size;
      if (got !== size) throw new Error(`${got} of ${size} bytes are on disk`);
    } catch (e) {
      return { folder, written, failed: { path: f.path, reason: e instanceof Error ? e.message : String(e) } };
    }
    written.push(f.path);
    onProgress?.(written.length / files.length);
  }
  return { folder, written, failed: null };
}

/** Files from a folder input or a drop. The first folder is the same for all, and is the name. */
export function looseFolder(files: readonly { path: string; blob: Blob }[], name?: string): SessionFolder {
  const all = new Map(files.filter((f) => !leftOut(f.path)).map((f) => [f.path, f.blob]));
  const tops = new Set([...all.keys()].map((p) => (p.includes("/") ? p.slice(0, p.indexOf("/")) : "")));
  const top = tops.size === 1 ? [...tops][0]! : "";
  return {
    name: name || top || "session",
    source: "files",
    write: null,
    list: async () => [...all].map(([path, b]) => ({ path, size: b.size })),
    async read(path, range) {
      const b = all.get(path);
      if (!b) throw new FolderError(`"${path}" is not among the files.`);
      return range ? b.slice(range.from, range.to) : b;
    },
  };
}
