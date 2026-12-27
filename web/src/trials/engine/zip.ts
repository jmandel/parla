import type { OutputFile } from "./types";

const table = Uint32Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c;
});

function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of bytes) c = table[(c ^ b) & 255]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** A zip without compression: .mat files are compressed already. For less than 4 GB and 65,535 files. */
export function zip(files: OutputFile[], date = new Date()): Uint8Array {
  const encoder = new TextEncoder();
  const time = (date.getHours() << 11) | (date.getMinutes() << 5) | (date.getSeconds() >> 1);
  const day = ((date.getFullYear() - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate();
  const entries = files.map((f) => ({ name: encoder.encode(f.path), bytes: f.bytes, crc: crc32(f.bytes), at: 0 }));
  const size = entries.reduce((sum, e) => sum + 30 + 46 + 2 * e.name.length + e.bytes.length, 22);
  const out = new Uint8Array(size);
  const view = new DataView(out.buffer);
  let at = 0;
  const u16 = (v: number) => (view.setUint16(at, v, true), (at += 2));
  const u32 = (v: number) => (view.setUint32(at, v, true), (at += 4));
  const raw = (b: Uint8Array) => (out.set(b, at), (at += b.length));
  /** Version, flags (names in UTF-8), no compression, time, sizes. */
  const common = (e: (typeof entries)[number]) => {
    u16(20), u16(0x0800), u16(0), u16(time), u16(day), u32(e.crc), u32(e.bytes.length), u32(e.bytes.length), u16(e.name.length), u16(0);
  };
  for (const e of entries) {
    e.at = at;
    u32(0x04034b50), common(e), raw(e.name), raw(e.bytes);
  }
  const directory = at;
  for (const e of entries) {
    u32(0x02014b50), u16(20), common(e), u16(0), u16(0), u16(0), u32(0), u32(e.at), raw(e.name);
  }
  const length = at - directory;
  u32(0x06054b50), u16(0), u16(0), u16(entries.length), u16(entries.length), u32(length), u32(directory), u16(0);
  return out;
}
