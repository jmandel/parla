// Compresses the program, the model and the dictionary of the MFA aligner, and writes files.ts with the sizes of everything it loads.
// Usage: bun pack-mfa.ts <folder of build-mfa.sh>
import { rm } from "node:fs/promises";

const folder = process.argv[2]!;
const sizes: Record<string, number> = {};
async function write(name: string, content: Uint8Array): Promise<void> {
  const packed = Bun.gzipSync(content as Uint8Array<ArrayBuffer>, { level: 9 });
  sizes[name] = packed.length;
  await Bun.write(`${folder}/${name}.gz`, packed);
}
for (const name of ["model.data", "dictionary.data"]) {
  await write(name, await Bun.file(`${folder}/${name}`).bytes());
  await rm(`${folder}/${name}`);
}
await write("parla_mfa.wasm", await Bun.file(`${folder}/parla_mfa_bg.wasm`).bytes());
const worker = await Bun.build({ entrypoints: [`${import.meta.dir}/../src/engine/mfa/worker.ts`], target: "browser", minify: true });
await write("mfa.worker.js", new Uint8Array(await worker.outputs[0]!.arrayBuffer()));

const all = Object.keys(sizes).sort();
await Bun.write(
  `${folder}/files.ts`,
  [
    "// Written by web/scripts/pack-mfa.ts.",
    ...all.map((name, i) => `import file${i} from "./${name}.gz" with { type: "file" };`),
    "/** Addresses, and sizes as they are sent. */",
    "export const FILES: Record<string, { url: string; bytes: number } | undefined> = {",
    ...all.map((name, i) => `  ${JSON.stringify(name)}: { url: file${i}, bytes: ${sizes[name]} },`),
    "};",
    "",
  ].join("\n"),
);
