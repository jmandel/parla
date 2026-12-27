// Measures the "Speed" table of docs/SPEC.md on a 60 s recording. Run `bun run build` first, on an idle machine.
//   bun e2e/speed.ts [recording.wav]
import { join } from "node:path";
import type { Page } from "playwright-core";
import { AUDIO, launch, open, serve } from "./harness";

/** The male sentence, repeated for 60 s. */
async function sixtySeconds(): Promise<Uint8Array> {
  const source = await Bun.file(join(AUDIO, "sentence_male.wav")).bytes();
  const samples = source.subarray(44);
  const size = 60 * 44100 * 2;
  const out = new Uint8Array(44 + size);
  out.set(source.subarray(0, 44));
  for (let at = 0; at < size; at += samples.length) out.set(samples.subarray(0, Math.min(samples.length, size - at)), 44 + at);
  const header = new DataView(out.buffer);
  header.setUint32(4, 36 + size, true);
  header.setUint32(40, size, true);
  return out;
}

const RUNS = Number(process.env.RUNS ?? 3);
const GPU = process.env.GPU ? ["--enable-gpu", "--use-angle=vulkan", "--enable-features=Vulkan", "--ignore-gpu-blocklist", "--enable-gpu-rasterization"] : [];
const bytes = process.argv[2] ? await Bun.file(process.argv[2]).bytes() : await sixtySeconds();
const site = serve();
const browser = await launch(GPU);
const rows = new Map<string, number[]>();
const note = (what: string, ms: number) => rows.set(what, [...(rows.get(what) ?? []), ms]);

const drop = (page: Page) =>
  page.evaluate(() => {
    const t = new DataTransfer();
    t.items.add(new File([(window as any).recording], "long.wav"));
    performance.clearMarks();
    (window as any).start = performance.now();
    window.dispatchEvent(new DragEvent("drop", { dataTransfer: t, bubbles: true, cancelable: true }));
  });
/** Milliseconds from `start` until the condition holds in a frame. */
const until = (page: Page, condition: string) =>
  page.evaluate(
    ([c]) =>
      new Promise<number>((done, fail) => {
        const test = new Function(`return ${c}`);
        const check = () => {
          const t = performance.now() - (window as any).start;
          if (test()) done(t);
          else if (t > 60_000) fail(new Error(`Waited in vain for ${c}`));
          else requestAnimationFrame(check);
        };
        check();
      }),
    [condition],
  );
const cell = (label: string) => `[...document.querySelectorAll(".measurements tr")].find((r) => r.firstChild.textContent === "${label}")?.children[1]`;
const known = (label: string) => `(() => { const c = ${cell(label)}; return c && !c.classList.contains("pending") && !document.querySelector(".outdated"); })()`;

/** Frame times while `act` runs. */
async function frames(page: Page, what: string, act: () => Promise<void>): Promise<void> {
  await page.evaluate(() => {
    const w = window as any;
    w.times = [];
    w.working = [];
    w.recordFrames = true;
    let last = performance.now();
    const next = (now: number) => {
      if (!w.recordFrames) return;
      w.times.push(now - last);
      last = now;
      requestAnimationFrame(next);
    };
    requestAnimationFrame(next);
    w.observer = new PerformanceObserver((l) => l.getEntries().forEach((e) => w.working.push(e.duration)));
    w.observer.observe({ type: "longtask" });
  });
  await act();
  const { times, long } = await page.evaluate(() => {
    const w = window as any;
    w.recordFrames = false;
    w.observer.disconnect();
    return { times: w.times.slice(1) as number[], long: w.working as number[] };
  });
  times.sort((a, b) => a - b);
  const at = (q: number) => times[Math.min(times.length - 1, Math.floor(q * times.length))]!.toFixed(1);
  const slow = times.filter((t) => t > 25).length;
  console.log(`${what}: ${times.length} frames, median ${at(0.5)} ms, 95% ${at(0.95)}, worst ${at(1)}; ${slow} over 25 ms; long tasks ${long.map(Math.round).join(" ") || "none"}`);
}

for (let run = 0; run < RUNS; run++) {
  const { page } = await open(browser, site.url, {});
  await page.waitForTimeout(500);
  await page.reload();
  note("App ready, from cache", await page.waitForSelector(".empty .primary").then(() => page.evaluate(() => performance.getEntriesByName("drawn app")[0]!.startTime)));
  await page.waitForTimeout(500);
  await page.evaluate((b) => ((window as any).recording = Uint8Array.from(atob(b), (c) => c.charCodeAt(0))), Buffer.from(bytes).toString("base64"));
  await page.getByRole("button", { name: "Open", exact: true }).waitFor();
  await page.evaluate(() => localStorage.setItem("praatrs", JSON.stringify({ layers: { spectrogram: true, pitch: true, formants: true, intensity: true } })));
  await page.reload();
  await page.waitForSelector(".empty .primary");
  await page.evaluate((b) => ((window as any).recording = Uint8Array.from(atob(b), (c) => c.charCodeAt(0))), Buffer.from(bytes).toString("base64"));
  await page.waitForTimeout(500);
  await drop(page);
  note("Voice report", await until(page, known("Jitter (local)")));
  note("Harmonicity", await until(page, known("Mean, without silence")));
  note("CPPS", await until(page, known("CPPS")));
  const marks = await page.evaluate(() => Object.fromEntries(performance.getEntriesByType("mark").map((m) => [m.name, m.startTime - (window as any).start])));
  for (const w of ["waveform", "spectrogram", "pitch", "formants", "intensity"]) note(`${w[0]!.toUpperCase()}${w.slice(1)} drawn`, marks[`drawn ${w}`]!);

  const box = (await page.locator("#tracks").boundingBox())!;
  const middle = box.y + box.height / 2;
  await page.evaluate(() => addEventListener("pointerup", () => ((window as any).start = performance.now()), true));
  await page.mouse.move(box.x + 300, middle);
  await page.mouse.down();
  await page.mouse.move(box.x + 320, middle, { steps: 3 });
  await page.mouse.up();
  note("New selection (1.4 s) measured, without CPPS", await until(page, known("Jitter (local)")));
  note("New selection, CPPS", await until(page, known("CPPS")));
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);

  await page.evaluate(() => {
    const w = window as any;
    w.before = document.querySelector(".values.columns tbody td")!.textContent;
    addEventListener("change", () => (w.start = performance.now()), true);
  });
  await page.getByLabel("Speaker").selectOption({ label: "Adult male" });
  note("Changed formant ceiling, new values", await until(page, `document.querySelector(".values.columns tbody td").textContent !== window.before`));
  await until(page, known("CPPS"));
  await page.waitForTimeout(500);

  if (run === RUNS - 1) {
    console.log(await page.evaluate(() => {
      const gl = document.createElement("canvas").getContext("webgl");
      const info = gl?.getExtension("WEBGL_debug_renderer_info");
      return `Renderer: ${gl && info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : "none"}`;
    }));
    await page.mouse.move(box.x + 500, middle);
    await frames(page, "Zoom in and out", async () => {
      await page.keyboard.down("Control");
      for (let i = 0; i < 60; i++) await page.mouse.wheel(0, -50).then(() => page.waitForTimeout(12));
      for (let i = 0; i < 40; i++) await page.mouse.wheel(0, 50).then(() => page.waitForTimeout(12));
      await page.keyboard.up("Control");
    });
    await frames(page, "Scroll", async () => {
      for (let i = 0; i < 120; i++) await page.mouse.wheel(0, 40).then(() => page.waitForTimeout(12));
    });
    await frames(page, "Drag a selection", async () => {
      await page.mouse.move(box.x + 200, middle);
      await page.mouse.down();
      for (let i = 0; i < 100; i++) await page.mouse.move(box.x + 200 + i * 5, middle).then(() => page.waitForTimeout(12));
      await page.mouse.up();
    });
    await page.keyboard.press("Enter");
    await page.keyboard.type("x");
    await page.keyboard.press("Enter");
    await frames(page, "Drag a boundary", async () => {
      const tier = (await page.locator(".tier-body").boundingBox())!;
      await page.mouse.move(box.x + 200, tier.y + 10);
      await page.mouse.down();
      for (let i = 0; i < 80; i++) await page.mouse.move(box.x + 200 + i * 3, tier.y + 10).then(() => page.waitForTimeout(12));
      await page.mouse.up();
    });
  }
  await page.context().close();
}
for (const [what, times] of rows) console.log(`${what}: ${times.map((t) => Math.round(t)).join(", ")} ms`);
await browser.close();
site.stop();
