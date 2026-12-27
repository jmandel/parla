// Run recognisers over the test sets in Chromium, one thread, without cross-origin isolation, as on GitHub Pages.
// usage: bun run.ts WORKDIR texts CANDIDATE... [-- SET...]    what each hears: WORKDIR/results/CANDIDATE.json
//        bun run.ts WORKDIR speed CANDIDATE...                time and memory for 3 s, 10 s and 30 s (take it under the lock)
// WORKDIR holds data/sets (get_testsets.py), models, target and npm (docs/speech-models.md says how).
import { chromium } from "../../../web/node_modules/playwright-core";
import { readFileSync, existsSync, mkdirSync } from "node:fs";
import { join, resolve, normalize } from "node:path";

const [work, mode, ...rest] = process.argv.slice(2);
const root = resolve(work!);
const cut = rest.indexOf("--");
const names = cut < 0 ? rest : rest.slice(0, cut);
const only = cut < 0 ? [] : rest.slice(cut + 1);

const server = Bun.serve({
  port: 0,
  idleTimeout: 120,
  fetch(q) {
    const path = normalize(decodeURIComponent(new URL(q.url).pathname));
    if (path === "/") return new Response("<!doctype html><title>recognisers</title>", { headers: { "content-type": "text/html" } });
    const file = Bun.file(path.startsWith("/bench/") ? join(import.meta.dir, path.slice(7)) : join(root, path));
    return file.size ? new Response(file) : new Response("no", { status: 404 });
  },
});

mkdirSync(join(root, "results"), { recursive: true });

async function session(name: string) {
  const gpu = name.endsWith("webgpu") ? ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan"] : [];
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM ?? "/usr/bin/chromium", headless: true, args: gpu });
  const cdp = await browser.newBrowserCDPSession();
  /** Peak resident memory of the page's process, MB. The browser names its own processes. */
  const peak = async () => {
    const { processInfo } = await cdp.send("SystemInfo.getProcessInfo");
    const mb = processInfo.filter((p) => p.type === "renderer").map((p) => Number(/VmHWM:\s+(\d+)/.exec(readFileSync(`/proc/${p.id}/status`, "utf8"))?.[1] ?? 0) / 1024);
    return Math.round(Math.max(0, ...mb));
  };
  const page = await browser.newPage();
  page.on("console", (m) => m.type() === "error" && console.error("  page:", m.text().slice(0, 300)));
  await page.goto(server.url.href);
  await page.evaluate(() => {
    const w = new Worker("/bench/worker.js", { type: "module" });
    const waiting = new Map<number, (r: unknown) => void>();
    let id = 0;
    w.onmessage = (e) => waiting.get(e.data.id)!(e.data);
    (globalThis as any).ask = (m: object) => new Promise((r) => (waiting.set(++id, r), w.postMessage({ ...m, id })));
  });
  if (await page.evaluate(() => crossOriginIsolated)) throw new Error("this must run without isolation");
  const blank = await peak();
  const ask = (m: object) => page.evaluate((m) => (globalThis as any).ask(m), m) as Promise<any>;
  const loaded = await ask({ call: "load", name });
  if (loaded.error) throw new Error(loaded.error);
  return { ask, loadMs: loaded.ms as number, blank, peak, close: () => browser.close() };
}

for (const name of names) {
  const s = await session(name);
  if (mode === "speed") {
    const line = [name, `load ${Math.round(s.loadMs)} ms`];
    for (const seconds of [3, 10, 30]) {
      const ms: number[] = [];
      for (let k = 0; k < 4; k++) ms.push((await s.ask({ call: "run", url: `/data/sets/ked/kdt_001.wav`, seconds })).ms ?? NaN);
      line.push(`${seconds} s: ${Math.round(Math.min(...ms))} ms (first ${Math.round(ms[0]!)}), page ${await s.peak()} MB`);
    }
    console.log(line.join("; "), `(blank page ${s.blank} MB)`);
  } else {
    const file = join(root, `results/${name}.json`);
    const results = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
    const sets = JSON.parse(readFileSync(join(root, "data/sets/sets.json"), "utf8"));
    for (const set of only.length ? only : Object.keys(sets)) {
      if (!sets[set]) continue;
      const out: Record<string, unknown> = {};
      let ms = 0, failed = 0;
      for (const item of sets[set]) {
        const r = await s.ask({ call: "run", url: `/data/sets/${item.file}` });
        delete r.id;
        if (r.error && !failed++) console.error(`  ${name} ${item.file}: ${r.error}`);
        ms += r.ms ?? 0;
        out[item.file] = r;
      }
      results[set] = out;
      console.log(name, set, sets[set].length, `${(ms / 1000).toFixed(1)} s`, failed ? `${failed} FAILED` : "");
      await Bun.write(file, JSON.stringify(results));
    }
  }
  await s.close();
}
server.stop();
