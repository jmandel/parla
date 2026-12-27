// Static production build in dist/. All paths are relative, so it works from any folder.
import { cp, readdir, rm } from "node:fs/promises";
import { writeServiceWorker } from "./scripts/service-worker";

const root = import.meta.dir;
await rm(`${root}/dist`, { recursive: true, force: true });
const pages = (await readdir(root)).filter((f) => f.endsWith(".html"));
const result = await Bun.build({
  entrypoints: pages.map((f) => `${root}/${f}`),
  outdir: `${root}/dist`,
  minify: !process.env.PLAIN,
  splitting: true,
  publicPath: "./",
  define: { "process.env.NODE_ENV": '"production"' },
});
for (const o of result.outputs) console.log(`${o.path.slice(root.length + 1)}  ${(o.size / 1024).toFixed(0)} KB`);
// What the pages may load and connect to. The recorder starts its worker and its worklet from blobs. Only Trials reaches other servers: for a session from an address, after a question.
const policy = (connect: string) =>
  `default-src 'none'; script-src 'self' 'wasm-unsafe-eval' blob:; worker-src 'self' blob:; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; ` +
  `manifest-src 'self'; connect-src ${connect}; base-uri 'none'; form-action 'none'`;
for (const f of pages) {
  const path = `${root}/dist/${f}`;
  const connect = f === "trials.html" ? "'self' https: http://localhost:* http://127.0.0.1:*" : "'self'";
  const html = (await Bun.file(path).text()).replace(/<meta charset="utf-8"\s*\/?>/, (m) => `${m}\n    <meta http-equiv="Content-Security-Policy" content="${policy(connect)}" />`);
  if (!html.includes("Content-Security-Policy")) throw new Error(`${f} has no place for its policy.`);
  await Bun.write(path, html);
}
// Files whose names must stay as they are.
await cp(`${root}/public`, `${root}/dist`, { recursive: true });
await cp(`${root}/samples`, `${root}/dist/samples`, { recursive: true, filter: (file) => !file.endsWith(".py") });
await writeServiceWorker(`${root}/dist`);
