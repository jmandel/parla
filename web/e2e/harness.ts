// Serves the production build from a sub-path and opens it in Chromium.
import { existsSync } from "node:fs";
import { join } from "node:path";
import { type Browser, type BrowserContextOptions, type Page, chromium } from "playwright-core";

export const AUDIO = join(import.meta.dir, "../../parity/audio");
export const DIST = join(import.meta.dir, "../dist");

export function serve(folder = DIST) {
  /** Files that were asked for, by a page or by its service worker. */
  const asked: string[] = [];
  const server = Bun.serve({
    port: 0,
    async fetch(request) {
      const { pathname } = new URL(request.url);
      if (!pathname.startsWith("/some/where/")) return new Response("Not here", { status: 404 });
      asked.push(pathname.slice("/some/where/".length));
      const file = Bun.file(join(folder, pathname.slice("/some/where/".length) || "index.html"));
      return (await file.exists()) ? new Response(file) : new Response("Missing", { status: 404 });
    },
  });
  const url = `http://localhost:${server.port}/some/where/`;
  return { url, asked, app: `${url}app.html`, stop: () => server.stop(true) };
}

const CHROMIUM = process.env.CHROMIUM ?? ["/usr/bin/chromium", "/usr/bin/google-chrome"].find(existsSync);

export const launch = (args: string[] = []): Promise<Browser> =>
  chromium.launch({ executablePath: CHROMIUM, args: ["--autoplay-policy=no-user-gesture-required", ...args] });

export interface Session {
  page: Page;
  /** Errors in the console and failed requests. */
  problems: string[];
}

export async function open(browser: Browser, url: string, options: BrowserContextOptions & { text?: number; findWords?: boolean } = {}): Promise<Session> {
  const { text, findWords = false, ...rest } = options;
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true, ...rest });
  const page = await context.newPage();
  const problems: string[] = [];
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.on("pageerror", (e) => problems.push(String(e)));
  page.on("requestfailed", (r) => problems.push(`${r.url()} ${r.failure()?.errorText}`));
  // Otherwise every recording gets labels a moment after it was opened, in the middle of other tests.
  if (!findWords) await page.addInitScript(() => localStorage.getItem("parla") ?? localStorage.setItem("parla", JSON.stringify({ autoWords: false })));
  if (text) {
    await page.addInitScript((size) => {
      const add = () => {
        const s = document.createElement("style");
        s.textContent = `html{font-size:${size}%}`;
        document.documentElement.append(s);
      };
      if (document.documentElement) add();
      else document.addEventListener("DOMContentLoaded", add);
    }, text);
  }
  await page.goto(url);
  return { page, problems };
}

/** Opens files as a drop would, without the file chooser of the system. */
export async function openFiles(page: Page, ...names: string[]): Promise<void> {
  const files = await Promise.all(
    names.map(async (n) => ({ name: n.split("/").at(-1)!, data: Buffer.from(await Bun.file(n.startsWith("/") ? n : join(AUDIO, n)).arrayBuffer()).toString("base64") })),
  );
  await page.evaluate((list) => {
    const t = new DataTransfer();
    for (const f of list) t.items.add(new File([Uint8Array.from(atob(f.data), (c) => c.charCodeAt(0))], f.name));
    window.dispatchEvent(new DragEvent("drop", { dataTransfer: t, bubbles: true, cancelable: true }));
  }, files);
}

/** The analysis settings are behind the heading "Settings". */
export async function openSettings(page: Page): Promise<void> {
  const heading = page.getByRole("button", { name: /^Settings/ });
  if ((await heading.getAttribute("aria-expanded")) === "false") await heading.click();
}

/** Waits until no measurement is pending and gives the browser time to draw. */
export async function settled(page: Page): Promise<void> {
  await page.waitForSelector('.measurements:not([aria-busy="true"]) .values', { timeout: 6_000 });
  await page.waitForTimeout(400);
}
