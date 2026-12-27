// Where files come from and go to (docs/TRIALS.md, "Where a session comes from"). Independent of the pages that use it.

export interface FolderFile {
  /** From the folder itself, with "/" between names, e.g. "sp404/data.mat". Never absolute, never with "..". */
  path: string;
  size: number;
}

/** A file to write. */
export interface NewFile {
  path: string;
  bytes: Uint8Array | Blob;
}

export interface Written {
  /** The new folder, e.g. "praatrs-2026-12-26" or, if that exists, "praatrs-2026-12-26-2". */
  folder: string;
  /** Files that are complete on disk. */
  written: string[];
  /** The file at which writing stopped, and why; the files after it were not written either. */
  failed: { path: string; reason: string } | null;
}

export interface SessionFolder {
  readonly name: string;
  readonly source: "directory" | "files" | "zip";
  /** Address, for a zip from the web. */
  readonly url?: string;
  /** All files, except hidden ones and the results that praatrs wrote earlier (folders "praatrs-<date>"). */
  list(): Promise<FolderFile[]>;
  /** The file, or bytes `from` up to `to` of it. The Blob is backed by the disk where possible: it can be posted to a worker without a copy. */
  read(path: string, range?: { from: number; to: number }): Promise<Blob>;
  /** Writes into a new folder beside the files; nothing that exists is changed. May ask for permission, so call it on a click.
   * `inside`: the folder within this one that gets the new folder, e.g. that of one participant.
   * null where the source cannot be written: offer a zip instead. */
  readonly write: ((files: readonly NewFile[], onProgress?: (fraction: number) => void, inside?: string) => Promise<Written>) | null;
}

/** What is kept in the browser to open the folder again later (IndexedDB can store all of it). */
export type Remembered =
  | { source: "directory"; name: string; handle: FileSystemDirectoryHandle }
  | { source: "files"; name: string; files: { path: string; blob: Blob }[] }
  | { source: "zip"; name: string; blob: Blob; url?: string };

/** A failure whose message is fit to show. */
export class FolderError extends Error {
  override name = "FolderError";
}
