// A browser page with the real engine and sessions from folders on this computer.
import { readdir } from "node:fs/promises";
import { join } from "node:path";
import type { Page } from "playwright-core";
import type { SessionFolder } from "../../src/files/types";
import type { createTrialsEngine as Create } from "../../src/trials/engine/client";
import { launch } from "../harness";

declare global {
  // In the page.
  var createTrialsEngine: typeof Create;
  var serverFolder: (address: string) => Promise<SessionFolder>;
}

export async function enginePage(folders: Record<string, string>): Promise<{ page: Page; close: () => Promise<void>; problems: string[] }> {
  const built = await Bun.build({ entrypoints: [join(import.meta.dir, "engine-page.ts")], target: "browser" });
  const outputs = new Map(built.outputs.map((o) => [o.path.replace(/^\.\//, "/"), o]));
  const entry = built.outputs.find((o) => o.kind === "entry-point")!;
  const server = Bun.serve({
    port: 0,
    async fetch(request) {
      const path = decodeURIComponent(new URL(request.url).pathname);
      if (path === "/") return new Response(`<!doctype html><script type="module" src="${entry.path.replace(/^\.\//, "/")}"></script>`, { headers: { "content-type": "text/html" } });
      if (path === "/favicon.ico") return new Response(null, { status: 204 });
      const asset = outputs.get(path);
      if (asset) return new Response(asset);
      const [, name, ...rest] = path.split("/");
      const root = folders[name ?? ""];
      if (!root) return new Response("Missing", { status: 404 });
      if (rest.join("/") === "list.json") {
        const files = (await readdir(root, { recursive: true, withFileTypes: true })).filter((f) => f.isFile());
        const paths = files.map((f) => join(f.parentPath, f.name));
        return Response.json(paths.map((p) => ({ path: p.slice(root.length + 1), size: Bun.file(p).size })));
      }
      return new Response(Bun.file(join(root, ...rest)));
    },
  });
  const browser = await launch();
  const page = await (await browser.newContext()).newPage();
  const problems: string[] = [];
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.on("pageerror", (e) => problems.push(String(e)));
  await page.goto(`http://localhost:${server.port}/`);
  await page.waitForFunction(() => "createTrialsEngine" in globalThis);
  return {
    page,
    problems,
    close: async () => {
      await browser.close();
      server.stop(true);
    },
  };
}
