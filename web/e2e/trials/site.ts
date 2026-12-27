// The page with the stand-in engine, built for a test and opened with a small zip as its session.
import { join } from "node:path";
import type { Browser, BrowserContextOptions } from "playwright-core";
import { makeZip } from "../../src/files/testing";
import { open } from "../harness";

export async function mockSite() {
  const built = await Bun.build({ entrypoints: [join(import.meta.dir, "mock.html")], publicPath: "./" });
  const files = new Map(built.outputs.map((o) => [`/${o.path.replace(/^\.?\//, "")}`, o]));
  const zip = makeZip([{ path: "sp000/expt.mat", bytes: new Uint8Array(200).fill(7) }, { path: "sp000/data.mat", bytes: new Uint8Array(3000).fill(9) }]);
  const server = Bun.serve({
    port: 0,
    async fetch(r) {
      const { pathname } = new URL(r.url);
      if (pathname === "/example-session.zip") return new Response(zip);
      const file = files.get(pathname === "/" ? "/mock.html" : pathname);
      return file ? new Response(file, { headers: { "content-type": file.type } }) : new Response("Missing", { status: 404 });
    },
  });
  return { url: `http://localhost:${server.port}/`, stop: () => server.stop(true) };
}

/** Opens the example session and waits until everything is analysed. */
export async function openMock(browser: Browser, url: string, options: BrowserContextOptions & { text?: number } = {}) {
  const s = await open(browser, `${url}#sample`, options);
  s.page.setDefaultTimeout(8000);
  await s.page.waitForFunction(() => document.querySelector(".trials header .file-name, .trials .which") && !document.querySelector(".analysing"), null, { timeout: 10_000 });
  await s.page.waitForTimeout(500);
  return s;
}
