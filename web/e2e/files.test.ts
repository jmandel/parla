// Every source of a session through the same questions, in a real browser.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import type { Browser, Page } from "playwright-core";
import type * as Files from "../src/files";
import type { SessionFolder } from "../src/files";
import type { directoryFolder as DirectoryFolder } from "../src/files/disk";
import { makeZip } from "../src/files/testing";
import { launch } from "./harness";

declare const files: typeof Files;
declare const directoryFolder: typeof DirectoryFolder;
declare const folder: SessionFolder;

const bytes = (n: number, seed: number) => Uint8Array.from({ length: n }, (_, i) => (i * i * seed) >> 3);
const session = [
  { path: "s1/data.mat", bytes: bytes(700_000, 7), stored: true },
  { path: "s1/expt.mat", bytes: bytes(5000, 3) },
  { path: "s1/trials/1.mat", bytes: bytes(400, 5) },
  { path: "s1/trials/2.mat", bytes: new Uint8Array(0) },
];
const hidden = [{ path: "s1/.DS_Store", bytes: bytes(9, 1) }, { path: "s1/praatrs-2025-01-01/trials/1.mat", bytes: bytes(9, 1) }];
const zip = makeZip([...session, ...hidden]);

let browser: Browser;
let page: Page;
const servers: ReturnType<typeof Bun.serve>[] = [];
const address = (i: number) => `http://localhost:${servers[i]!.port}/`;
beforeAll(async () => {
  const built = await Bun.build({ entrypoints: [`${import.meta.dir}/files-page.ts`], target: "browser" });
  const script = await built.outputs[0]!.text();
  const serve = (headers: Record<string, string>) =>
    Bun.serve({
      port: 0,
      fetch: (r) => {
        const { pathname } = new URL(r.url);
        if (pathname === "/") return new Response(`<!doctype html><script type="module">${script.replaceAll("</script", "<\\/script")}</script>`, { headers: { "content-type": "text/html" } });
        if (pathname === "/data/s1.zip") return new Response(zip, { headers });
        return new Response("Missing", { status: 404, headers });
      },
    });
  servers.push(serve({}), serve({ "access-control-allow-origin": "*" }), serve({}));
  browser = await launch();
  page = await (await browser.newContext()).newPage();
  await page.goto(address(0));
  await page.waitForFunction(() => "files" in globalThis);
  // The page unpacks the zip into the origin private file system, which has the same interface as a folder on disk.
  await page.evaluate(async (list) => {
    const root = await navigator.storage.getDirectory();
    for (const [path, content] of list) {
      const parts = path.split("/");
      let d = await root.getDirectoryHandle("study", { create: true });
      for (const p of parts.slice(0, -1)) d = await d.getDirectoryHandle(p, { create: true });
      const out = await (await d.getFileHandle(parts.at(-1)!, { create: true })).createWritable();
      await out.write(Uint8Array.from(atob(content), (c) => c.charCodeAt(0)));
      await out.close();
    }
  }, [...session, ...hidden].map((f) => [f.path, Buffer.from(f.bytes).toString("base64")] as const));
}, 30_000);
afterAll(async () => {
  await browser?.close();
  for (const s of servers) void s.stop(true);
});

const drop = (named: { name: string; data: string }[]) =>
  page.evaluate(async (list) => {
    const t = new DataTransfer();
    for (const f of list) t.items.add(new File([Uint8Array.from(atob(f.data), (c) => c.charCodeAt(0))], f.name));
    Object.assign(globalThis, { opened: await files.dropped(t) });
  }, named);

const sources: Record<string, { open: () => Promise<unknown>; writes: boolean }> = {
  "folder on disk": {
    writes: true,
    open: () => page.evaluate(async () => {
      const handle = await (await navigator.storage.getDirectory()).getDirectoryHandle("study");
      Object.assign(globalThis, { opened: await files.reopen({ source: "directory", name: "study", handle }) });
    }),
  },
  "list of files": {
    writes: false,
    open: () => page.evaluate(async () => {
      const f = directoryFolder(await (await navigator.storage.getDirectory()).getDirectoryHandle("study"));
      const list = [];
      for (const { path } of await f.list()) list.push({ path, blob: await f.read(path) });
      Object.assign(globalThis, { opened: await files.reopen({ source: "files", name: "study", files: list }) });
    }),
  },
  "zip on disk": { writes: false, open: () => drop([{ name: "s1.zip", data: Buffer.from(zip).toString("base64") }]) },
  "zip on the web": {
    writes: false,
    open: () => page.evaluate(async (url) => Object.assign(globalThis, { opened: await files.fromWeb(url, () => {}) }), `${address(1)}data/s1.zip`),
  },
};

describe.each(Object.entries(sources))("%s", (_, source) => {
  // Everything is asked twice: of the folder just opened, and after it went through the browser's storage.
  test("lists and reads the session, also when it is opened again", async () => {
    await source.open();
    for (const again of [false, true]) {
      const answers = await page.evaluate(async (again) => {
        const opened = (globalThis as unknown as { opened: Files.Opened }).opened;
        const stored = await new Promise<Files.Remembered>((yes, no) => {
          const r = indexedDB.open("test", 1);
          r.onupgradeneeded = () => r.result.createObjectStore("s");
          r.onsuccess = () => {
            const t = r.result.transaction("s", "readwrite");
            t.objectStore("s").put(opened.remembered, 1);
            const got = t.objectStore("s").get(1);
            t.oncomplete = () => {
              r.result.close();
              yes(got.result as Files.Remembered);
            };
            t.onabort = () => no(t.error);
          };
        });
        const folder = again ? (await files.reopen(stored)).folder : opened.folder;
        Object.assign(globalThis, { folder });
        const digest = async (b: Blob) => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", await b.arrayBuffer()))).join();
        const list = (await folder.list()).sort((a, b) => (a.path < b.path ? -1 : 1));
        return {
          list,
          digests: await Promise.all(list.map(async (f) => digest(await folder.read(f.path)))),
          part: Array.from(new Uint8Array(await (await folder.read("s1/data.mat", { from: 1000, to: 1016 })).arrayBuffer())),
          missing: await folder.read("s1/none.mat").then(() => "read", (e: Error) => `${e.name}: ${e.message}`),
          writes: folder.write !== null,
          click: await files.needsClick(stored),
        };
      }, again);
      expect(answers.list).toEqual(session.map((f) => ({ path: f.path, size: f.bytes.length })));
      const wanted = await Promise.all(session.map(async (f) => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", f.bytes))).join()));
      expect(answers.digests).toEqual(wanted);
      expect(answers.part).toEqual(Array.from(session[0]!.bytes.slice(1000, 1016)));
      expect(answers.missing).toStartWith("FolderError: ");
      expect(answers.writes).toBe(source.writes);
      expect(answers.click).toBe(false);
    }
  }, 20_000);

  test("its copy in a folder is the same session, and results go beside it", async () => {
    await source.open();
    const got = await page.evaluate(async () => {
      const { folder } = (globalThis as unknown as { opened: Files.Opened }).opened;
      const root = await navigator.storage.getDirectory();
      const parent = await root.getDirectoryHandle(`copies-${crypto.randomUUID()}`, { create: true });
      const seen: number[] = [];
      const copy = await files.copyInto(parent, folder, (f) => seen.push(f));
      const before = await copy.opened.folder.list();
      const results = [{ path: "trials/1.mat", bytes: new Uint8Array([1, 2, 3]) }, { path: "log.json", bytes: new Blob(["{}"]) }];
      const first = await copy.opened.folder.write!(results);
      const second = await copy.opened.folder.write!(results);
      const d = await parent.getDirectoryHandle(copy.result.folder);
      const saved = await (await (await (await (await d.getDirectoryHandle(first.folder)).getDirectoryHandle("trials")).getFileHandle("1.mat")).getFile()).arrayBuffer();
      return { copy: copy.result, seen, before, after: await copy.opened.folder.list(), first, second, saved: [...new Uint8Array(saved)], today: files.resultsName() };
    });
    expect(got.copy.failed).toBeNull();
    expect(got.seen.at(-1)).toBe(1);
    expect(got.before).toEqual(session.map((f) => ({ path: f.path.slice(3), size: f.bytes.length })));
    expect(got.after).toEqual(got.before);
    expect(got.first).toEqual({ folder: got.today, written: ["trials/1.mat", "log.json"], failed: null });
    expect(got.second.folder).toBe(`${got.today}-2`);
    expect(got.saved).toEqual([1, 2, 3]);
  }, 20_000);
});

test("a failure half-way says what was written", async () => {
  await sources["folder on disk"]!.open();
  const got = await page.evaluate(async () => {
    const { folder } = (globalThis as unknown as { opened: Files.Opened }).opened;
    const one = new Uint8Array([1]);
    // A file cannot be a folder at the same time.
    return folder.write!([{ path: "a.mat", bytes: one }, { path: "a.mat/b.mat", bytes: one }, { path: "c.mat", bytes: one }]);
  });
  expect(got.written).toEqual(["a.mat"]);
  expect(got.failed!.path).toBe("a.mat/b.mat");
  expect(got.failed!.reason).not.toBe("");
});

test("addresses that cannot be read say why, with progress until then", async () => {
  const fail = (url: string) => page.evaluate((u) => files.fromWeb(u, () => {}).then(() => "opened", (e: Error) => `${e.name}: ${e.message}`), url);
  expect(await fail(`${address(2)}data/s1.zip`)).toContain("(CORS)");
  expect(await fail(`${address(1)}none.zip`)).toContain("404: there is no such file");
  const seen = await page.evaluate(async (u) => {
    const seen: [number, number | null][] = [];
    await files.fromWeb(u, (a, b) => seen.push([a, b]));
    return seen;
  }, `${address(1)}data/s1.zip`);
  expect(seen.at(-1)).toEqual([zip.length, zip.length]);
});
