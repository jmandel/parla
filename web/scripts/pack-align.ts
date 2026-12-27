// Compresses everything that aligning a text loads, so that its size is the same on every server: eSpeak's data ("common.data"
// with everything but the dictionaries, "<language>.data" with one dictionary each), the two WebAssembly modules and the
// worker. Writes files.ts with their sizes and the languages that can be spoken with these data.
// Usage: bun pack-align.ts <data folder> <folder of build-align.sh>
import { readdir } from "node:fs/promises";
import { pack } from "../src/engine/align/espeak";

const [from, to] = process.argv.slice(2) as [string, string];
const names = (await readdir(from, { recursive: true, withFileTypes: true }))
  .filter((f) => f.isFile())
  .map((f) => `${f.parentPath}/${f.name}`.slice(from.length + 1))
  .sort();
const read = async (name: string) => ({ name, bytes: await Bun.file(`${from}/${name}`).bytes() });
const dictionary = (name: string) => /^([^/]+)_dict$/.exec(name)?.[1];

const sizes: Record<string, number> = {};
async function write(name: string, content: Uint8Array): Promise<void> {
  const packed = Bun.gzipSync(content as Uint8Array<ArrayBuffer>, { level: 9 });
  sizes[name] = packed.length;
  await Bun.write(`${to}/${name}.gz`, packed);
}
await write("common.data", pack(await Promise.all(names.filter((n) => !dictionary(n)).map(read))));
for (const name of names.filter(dictionary)) await write(`${dictionary(name)}.data`, pack([await read(name)]));

// A voice file names the dictionary if it is not that of the first language.
const languages = [];
for (const name of names.filter((n) => n.startsWith("lang/"))) {
  const text = await Bun.file(`${from}/${name}`).text();
  const field = (key: string) => new RegExp(`^\\s*${key}[ \\t]+([^\\r\\n]*?)\\s*(//.*)?$`, "m").exec(text)?.[1];
  const needed = field("dictionary")?.split(/\s/)[0] ?? field("language")?.split(/[-\s]/)[0];
  if (needed && names.includes(`${needed}_dict`)) {
    languages.push({ code: name.slice("lang/".length), name: field("name") ?? name, dictionary: needed });
  }
}
languages.sort((a, b) => a.name.localeCompare(b.name));

await write("espeak.wasm", await Bun.file(`${to}/espeak.wasm`).bytes());
await write("parla_align.wasm", await Bun.file(`${to}/parla_align_bg.wasm`).bytes());
const worker = await Bun.build({ entrypoints: [`${import.meta.dir}/../src/engine/align/worker.ts`], target: "browser", minify: true });
await write("align.worker.js", new Uint8Array(await worker.outputs[0]!.arrayBuffer()));

const all = Object.keys(sizes).sort();
await Bun.write(
  `${to}/files.ts`,
  [
    "// Written by web/scripts/pack-align.ts.",
    ...all.map((name, i) => `import file${i} from "./${name}.gz" with { type: "file" };`),
    "/** Addresses, and sizes as they are sent. */",
    "export const FILES: Record<string, { url: string; bytes: number } | undefined> = {",
    ...all.map((name, i) => `  ${JSON.stringify(name)}: { url: file${i}, bytes: ${sizes[name]} },`),
    "};",
    `export const LANGUAGES: { code: string; name: string; dictionary: string }[] = ${JSON.stringify(languages, null, 2)};`,
    "",
  ].join("\n"),
);
