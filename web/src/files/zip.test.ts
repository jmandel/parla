import { describe, expect, test } from "bun:test";
import { freeName, leftOut, resultsName, safePath } from "./paths";
import { type Part, makeZip } from "./testing";
import { sessionAddress } from "./web";
import { zipFolder } from "./zip";

const bytes = (n: number, seed = 1): Uint8Array => Uint8Array.from({ length: n }, (_, i) => (i * i * seed) >> 3);
const good: Part[] = [
  { path: "s1/expt.mat", bytes: bytes(5000) },
  { path: "s1/data.mat", bytes: bytes(300_000, 7), stored: true },
  { path: "s1/trials/1.mat", bytes: new Uint8Array(0) },
  { path: "s1/é.csv", bytes: bytes(10) },
];
const open = (parts: Part[], options?: Parameters<typeof makeZip>[1], limits?: { entries: number; unpacked: number }) =>
  zipFolder(new Blob([makeZip(parts, options)]), "https://example.org/data/s1.zip?x=1", undefined, limits);
const read = async (parts: Part[], path: string, options?: Parameters<typeof makeZip>[1]) => (await (await open(parts, options)).read(path)).bytes();

describe("zip", () => {
  test.each([{}, { comment: "PK\x05\x06 a comment that looks like an end" }, { zip64: true }])("reads what was put in %p", async (options) => {
    const f = await open(good, options);
    expect(f.name).toBe("s1");
    expect(f.write).toBeNull();
    expect(await f.list()).toEqual(good.map((p) => ({ path: p.path, size: p.bytes.length })));
    for (const p of good) expect(new Uint8Array(await (await f.read(p.path)).arrayBuffer())).toEqual(new Uint8Array(p.bytes));
    expect(await (await f.read("s1/data.mat", { from: 100, to: 164 })).bytes()).toEqual(good[1]!.bytes.slice(100, 164));
    await expect(f.read("s1/none.mat")).rejects.toThrow("not in the zip");
  });

  test("a zip made by another program", async () => {
    const dir = `${import.meta.dir}/../../../../../tmp/trials-web`;
    await Bun.$`mkdir -p ${dir}/z/s && cd ${dir} && printf hello > z/s/a.mat && printf x > z/s/.hidden && rm -f z.zip && python3 -m zipfile -c z.zip z/s`.quiet();
    const f = await zipFolder(Bun.file(`${dir}/z.zip`), "z.zip");
    expect(await f.list()).toEqual([{ path: "s/a.mat", size: 5 }]);
    expect(await (await f.read("s/a.mat")).text()).toBe("hello");
  });

  test.each(["../a.mat", "s/../../a.mat", "/etc/a.mat", "C:/a.mat", "..\\a.mat", "s//a.mat", "a\0.mat"])("refuses the path %p", async (path) => {
    await expect(open([{ path, bytes: bytes(3) }])).rejects.toThrow("not safe");
  });

  test("refuses too many files and too much content", async () => {
    await expect(open(good, {}, { entries: 3, unpacked: 1e9 })).rejects.toThrow("4 files");
    await expect(open(good, {}, { entries: 10, unpacked: 304_000 })).rejects.toThrow("unpacks to more");
  });

  test("stops when an entry is longer than it says", async () => {
    await expect(read([{ path: "a", bytes: new Uint8Array(1e6), size: 10 }], "a")).rejects.toThrow("damaged");
    await expect(read([{ path: "a", bytes: bytes(10), size: 11 }], "a")).rejects.toThrow("damaged");
  });

  test("notices damage", async () => {
    await expect(read([{ path: "a", bytes: bytes(10), crc: 1 }], "a")).rejects.toThrow("damaged");
    await expect(read([{ path: "a", bytes: bytes(10), crc: 1, stored: true }], "a")).rejects.toThrow("damaged");
    await expect(open([{ path: "a", bytes: bytes(10) }, { path: "a", bytes: bytes(11) }])).rejects.toThrow("damaged");
    await expect(open(good, { count: 9 })).rejects.toThrow("damaged");
    const whole = makeZip(good);
    await expect(zipFolder(new Blob([whole.slice(0, -100)]), "a.zip")).rejects.toThrow("not a zip file");
    await expect(zipFolder(new Blob([whole.slice(2000)]), "a.zip")).rejects.toThrow("damaged");
    await expect(zipFolder(new Blob([]), "a.zip")).rejects.toThrow("not a zip file");
    // Any single changed byte gives an error or the right content, never something else.
    for (let i = 0; i < 400; i++) {
      const b = makeZip([good[0]!]);
      b[Math.floor((i * b.length) / 400)]! ^= 0x55;
      const got = await zipFolder(new Blob([b]), "a.zip").then(async (f) => (f && (await f.list()).some((x) => x.path === "s1/expt.mat") ? (await f.read("s1/expt.mat")).bytes() : null)).catch((e: Error) => {
        expect(e.name).toBe("FolderError");
        return null;
      });
      if (got) expect(new Uint8Array(got)).toEqual(new Uint8Array(good[0]!.bytes));
    }
  });

  test("says why it cannot read an entry", async () => {
    await expect(open([{ path: "a", bytes: bytes(3), flags: 1 }])).rejects.toThrow("password");
    await expect(open([{ path: "a", bytes: bytes(3), method: 14 }])).rejects.toThrow("cannot read");
  });
});

test("paths", () => {
  expect(safePath("a\\b/c.mat")).toBe("a/b/c.mat");
  expect(["s/.git/x", "__MACOSX/s/a.mat", "s/praatrs-2026-12-26/trials/1.mat", "praatrs-2026-12-26-2/x"].map(leftOut)).toEqual([true, true, true, true]);
  expect(["s/data.mat", "praatrs-notes/a.csv", "s/praatrs-2026-12-26"].map(leftOut)).toEqual([false, false, false]);
  expect(resultsName(new Date(2026, 0, 5))).toBe("praatrs-2026-01-05");
  expect(freeName("praatrs-2026-01-05", ["x"])).toBe("praatrs-2026-01-05");
  expect(freeName("praatrs-2026-01-05", ["praatrs-2026-01-05", "praatrs-2026-01-05-2"])).toBe("praatrs-2026-01-05-3");
});

test("addresses", () => {
  expect(sessionAddress("#sample")).toBeNull();
  expect(sessionAddress("#session=https%3A%2F%2Fexample.org%2Fa.zip")!.href).toBe("https://example.org/a.zip");
  expect(() => sessionAddress("#session=http://example.org/a.zip")).toThrow("https");
  expect(() => sessionAddress("#session=file:///etc/passwd")).toThrow("https");
  expect(() => sessionAddress("#session=https://me:secret@example.org/a.zip")).toThrow("password");
  expect(() => sessionAddress("#session=nonsense")).toThrow("cannot be read");
});
