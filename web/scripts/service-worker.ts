// Writes the service worker for the files in `dist`. Runs last in the build.
import { join } from "node:path";
import { Glob } from "bun";

/** Not kept for offline use: Trials stores its large sample itself, and the pictures are for other sites, for installing, and for the start page. */
const ONLINE = ["samples/session.zip", "preview.png", "icon-maskable-512.png"];

export async function writeServiceWorker(dist: string): Promise<void> {
  const files: Record<string, string> = {};
  for (const path of [...new Glob("**/*").scanSync(dist)].sort()) {
    if (path === "service-worker.js" || path.endsWith(".webp") || ONLINE.includes(path)) continue;
    files[path] = new Bun.CryptoHasher("sha256").update(await Bun.file(join(dist, path)).bytes()).digest("hex");
  }
  const source = await Bun.file(join(import.meta.dir, "../src/offline/service-worker.js")).text();
  const filled = source.replace("/* the build puts the list here */ {}", JSON.stringify(files, null, 1));
  if (filled === source) throw new Error("The service worker has no place for the list of files.");
  await Bun.write(join(dist, "service-worker.js"), filled);
}
