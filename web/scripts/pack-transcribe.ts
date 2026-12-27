// Compresses the program that finds the words, and writes files.ts with the sizes of everything it loads.
// Usage: bun pack-transcribe.ts <folder of build-transcribe.sh>
import { readdir } from "node:fs/promises";

const folder = process.argv[2]!;
const write = (name: string, content: Uint8Array) => Bun.write(`${folder}/${name}.gz`, Bun.gzipSync(content as Uint8Array<ArrayBuffer>, { level: 9 }));
await write("parla_transcribe.wasm", await Bun.file(`${folder}/parla_transcribe_bg.wasm`).bytes());
const worker = await Bun.build({ entrypoints: [`${import.meta.dir}/../src/engine/transcribe/worker.ts`], target: "browser", minify: true });
await write("transcribe.worker.js", new Uint8Array(await worker.outputs[0]!.arrayBuffer()));

const all = (await readdir(folder)).filter((f) => f.endsWith(".gz")).sort();
await Bun.write(
  `${folder}/files.ts`,
  [
    "// Written by web/scripts/pack-transcribe.ts.",
    ...all.map((name, i) => `import file${i} from "./${name}" with { type: "file" };`),
    "/** Addresses, and sizes as they are sent. */",
    "export const FILES: Record<string, { url: string; bytes: number } | undefined> = {",
    ...all.map((name, i) => `  ${JSON.stringify(name.slice(0, -3))}: { url: file${i}, bytes: ${Bun.file(`${folder}/${name}`).size} },`),
    "};",
    "",
  ].join("\n"),
);
