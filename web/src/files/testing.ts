// Makes zip files for tests, sound and hostile ones.
import { crc32, deflateRawSync } from "node:zlib";

export interface Part {
  path: string;
  bytes: Uint8Array;
  stored?: boolean;
  /** What the zip claims, instead of the truth. */
  size?: number;
  crc?: number;
  flags?: number;
  method?: number;
}

export function makeZip(parts: Part[], { comment = "", count = parts.length, zip64 = false } = {}): Uint8Array<ArrayBuffer> {
  const out: Uint8Array[] = [];
  const central: Uint8Array[] = [];
  let at = 0;
  const push = (b: Uint8Array) => {
    out.push(b);
    at += b.length;
  };
  for (const p of parts) {
    const name = new TextEncoder().encode(p.path);
    const data = p.stored ? p.bytes : deflateRawSync(p.bytes);
    const size = p.size ?? p.bytes.length;
    const offset = at;
    const fields = (d: DataView, o: number, large: boolean) => {
      d.setUint16(o, 20, true);
      d.setUint16(o + 2, p.flags ?? 0x800, true);
      d.setUint16(o + 4, p.method ?? (p.stored ? 0 : 8), true);
      d.setUint32(o + 10, p.crc ?? crc32(p.bytes), true);
      d.setUint32(o + 14, large ? 0xffffffff : data.length, true);
      d.setUint32(o + 18, large ? 0xffffffff : size, true);
      d.setUint16(o + 22, name.length, true);
    };
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    fields(local, 4, false);
    push(new Uint8Array(local.buffer));
    push(name);
    push(data);
    const extra = new DataView(new ArrayBuffer(zip64 ? 28 : 0));
    if (zip64) {
      extra.setUint16(0, 1, true);
      extra.setUint16(2, 24, true);
      extra.setBigUint64(4, BigInt(size), true);
      extra.setBigUint64(12, BigInt(data.length), true);
      extra.setBigUint64(20, BigInt(offset), true);
    }
    const c = new DataView(new ArrayBuffer(46));
    c.setUint32(0, 0x02014b50, true);
    c.setUint16(4, 20, true);
    fields(c, 6, zip64);
    c.setUint16(30, extra.byteLength, true);
    c.setUint32(42, zip64 ? 0xffffffff : offset, true);
    central.push(new Uint8Array(c.buffer), name, new Uint8Array(extra.buffer));
  }
  const start = at;
  central.forEach(push);
  const size = at - start;
  if (zip64) {
    const place = at;
    const e = new DataView(new ArrayBuffer(76));
    e.setUint32(0, 0x06064b50, true);
    e.setBigUint64(4, 44n, true);
    e.setBigUint64(24, BigInt(count), true);
    e.setBigUint64(32, BigInt(count), true);
    e.setBigUint64(40, BigInt(size), true);
    e.setBigUint64(48, BigInt(start), true);
    e.setUint32(56, 0x07064b50, true);
    e.setBigUint64(64, BigInt(place), true);
    e.setUint32(72, 1, true);
    push(new Uint8Array(e.buffer));
  }
  const text = new TextEncoder().encode(comment);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, zip64 ? 0xffff : count, true);
  end.setUint16(10, zip64 ? 0xffff : count, true);
  end.setUint32(12, zip64 ? 0xffffffff : size, true);
  end.setUint32(16, zip64 ? 0xffffffff : start, true);
  end.setUint16(20, text.length, true);
  push(new Uint8Array(end.buffer));
  push(text);
  const all = new Uint8Array(at);
  let k = 0;
  for (const b of out) {
    all.set(b, k);
    k += b.length;
  }
  return all;
}
