// Reads zip files: the list from the end of the file, each entry when it is asked for. The zip may be hostile.
import { leftOut, safePath } from "./paths";
import { FolderError, type SessionFolder } from "./types";

export interface Limits {
  entries: number;
  /** Bytes after unpacking, all entries together. */
  unpacked: number;
}
export const LIMITS: Limits = { entries: 20_000, unpacked: 4 * 2 ** 30 };

interface Entry {
  path: string;
  method: number;
  crc: number;
  packed: number;
  size: number;
  /** Of its local header. */
  offset: number;
}

const END = 0x06054b50;
const END64 = 0x06064b50;
const LOCATOR64 = 0x07064b50;
const CENTRAL = 0x02014b50;
const LOCAL = 0x04034b50;
const FULL = 0xffffffff;

const damaged = (cause?: unknown) => new FolderError("This zip is damaged or incomplete.", { cause });
const view = async (blob: Blob, from: number, to: number) => {
  if (from < 0 || to > blob.size || from > to) throw damaged();
  return new DataView(await blob.slice(from, to).arrayBuffer());
};
const long = (d: DataView, at: number) => {
  const v = d.getBigUint64(at, true);
  if (v > BigInt(Number.MAX_SAFE_INTEGER)) throw damaged();
  return Number(v);
};

/** Where the list of entries lies. */
async function directory(blob: Blob): Promise<{ offset: number; size: number; count: number }> {
  // The end record is followed by a comment of at most 65535 bytes.
  const start = Math.max(0, blob.size - 65_557);
  const tail = await view(blob, start, blob.size);
  let at = tail.byteLength - 22;
  while (at >= 0 && !(tail.getUint32(at, true) === END && at + 22 + tail.getUint16(at + 20, true) <= tail.byteLength)) at--;
  if (at < 0) throw new FolderError("This is not a zip file, or it is incomplete.");
  const count = tail.getUint16(at + 10, true);
  const size = tail.getUint32(at + 12, true);
  const offset = tail.getUint32(at + 16, true);
  if (count !== 0xffff && size !== FULL && offset !== FULL) return { offset, size, count };
  if (at < 20 || tail.getUint32(at - 20, true) !== LOCATOR64) return { offset, size, count };
  const place = long(tail, at - 12);
  const end = await view(blob, place, place + 56);
  if (end.getUint32(0, true) !== END64) throw damaged();
  return { count: long(end, 32), size: long(end, 40), offset: long(end, 48) };
}

function nameOf(bytes: Uint8Array): string {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    // Old programs write another code page; any fixed reading gives distinct names.
    return new TextDecoder("latin1").decode(bytes);
  }
}

async function entries(blob: Blob, limits: Limits): Promise<Map<string, Entry>> {
  const { offset, size, count } = await directory(blob);
  if (count > limits.entries) throw new FolderError(`This zip holds ${count} files; at most ${limits.entries} are opened.`);
  const d = await view(blob, offset, offset + size);
  const found = new Map<string, Entry>();
  let total = 0;
  let at = 0;
  for (let i = 0; i < count; i++) {
    if (at + 46 > d.byteLength || d.getUint32(at, true) !== CENTRAL) throw damaged();
    const flags = d.getUint16(at + 8, true);
    const [nameSize, extraSize, commentSize] = [d.getUint16(at + 28, true), d.getUint16(at + 30, true), d.getUint16(at + 32, true)];
    const next = at + 46 + nameSize + extraSize + commentSize;
    if (next > d.byteLength) throw damaged();
    const raw = nameOf(new Uint8Array(d.buffer, d.byteOffset + at + 46, nameSize));
    const e = {
      method: d.getUint16(at + 10, true), crc: d.getUint32(at + 16, true), packed: d.getUint32(at + 20, true), size: d.getUint32(at + 24, true),
      offset: d.getUint32(at + 42, true),
    };
    // Values that do not fit in 32 bits stand in an extra field, in this order.
    for (let x = at + 46 + nameSize; x + 4 <= next - commentSize; x += 4 + d.getUint16(x + 2, true)) {
      if (d.getUint16(x, true) !== 1) continue;
      let y = x + 4;
      const end = Math.min(y + d.getUint16(x + 2, true), next - commentSize);
      for (const key of ["size", "packed", "offset"] as const) {
        if (e[key] !== FULL) continue;
        if (y + 8 > end) throw damaged();
        e[key] = long(d, y);
        y += 8;
      }
    }
    at = next;
    if (/[/\\]$/.test(raw)) continue;
    const path = safePath(raw);
    if (leftOut(path)) continue;
    if (flags & 1) throw new FolderError("This zip is protected with a password. Unpack it and open the folder.");
    if (e.method !== 0 && e.method !== 8) throw new FolderError(`"${path}" is packed in a way that browsers cannot read. Unpack the zip and open the folder.`);
    if (e.method === 0 && e.packed !== e.size) throw damaged();
    if (found.has(path)) throw damaged();
    total += e.size;
    if (total > limits.unpacked) throw new FolderError(`This zip unpacks to more than ${Math.round(limits.unpacked / 2 ** 30)} GB. Unpack it and open the folder.`);
    found.set(path, { path, ...e });
  }
  return found;
}

const TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
  return n >>> 0;
});

/** Unpacks one entry, and stops as soon as it is longer than the zip says. */
async function unpack(blob: Blob, e: Entry): Promise<Blob> {
  const head = await view(blob, e.offset, e.offset + 30);
  if (head.getUint32(0, true) !== LOCAL) throw damaged();
  const from = e.offset + 30 + head.getUint16(26, true) + head.getUint16(28, true);
  if (from + e.packed > blob.size) throw damaged();
  const packed = blob.slice(from, from + e.packed);
  const stream: ReadableStream<Uint8Array> = e.method === 0 ? packed.stream() : packed.stream().pipeThrough(new DecompressionStream("deflate-raw"));
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let size = 0;
  let crc = 0xffffffff;
  const reader = stream.getReader();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > e.size) throw damaged();
      for (let i = 0; i < value.length; i++) crc = TABLE[(crc ^ value[i]!) & 0xff]! ^ (crc >>> 8);
      if (e.method !== 0) parts.push(value as Uint8Array<ArrayBuffer>);
    }
  } catch (error) {
    void reader.cancel().catch(() => {});
    throw error instanceof FolderError ? error : damaged(error);
  }
  if (size !== e.size || (crc ^ 0xffffffff) >>> 0 !== e.crc) throw damaged();
  return e.method === 0 ? packed : new Blob(parts);
}

/** The name without folders, "?..." and ".zip". */
const plainName = (name: string) => name.replace(/[?#].*$/, "").replace(/^.*\//, "").replace(/\.zip$/i, "") || "session";

export async function zipFolder(blob: Blob, name: string, url?: string, limits = LIMITS): Promise<SessionFolder> {
  const all = await entries(blob, limits);
  // The largest file is read in parts; unpacking it once is enough.
  const unpacked = new Map<string, Promise<Blob>>();
  return {
    name: plainName(name),
    source: "zip",
    url,
    write: null,
    list: async () => [...all.values()].map(({ path, size }) => ({ path, size })),
    async read(path, range) {
      const e = all.get(path);
      if (!e) throw new FolderError(`"${path}" is not in the zip.`);
      let whole = unpacked.get(path);
      if (!whole) {
        whole = unpack(blob, e);
        unpacked.set(path, whole);
        whole.catch(() => unpacked.delete(path));
      }
      return range ? (await whole).slice(range.from, range.to) : whole;
    },
  };
}
