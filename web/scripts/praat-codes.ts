// Writes src/labels/codes.generated.ts: Praat's backslash codes, from its own table (kar/longchar.cpp).
// Usage: PRAAT_SRC=<folder of Praat's source> bun scripts/praat-codes.ts
import { join } from "node:path";

const source = process.env.PRAAT_SRC;
if (!source) throw new Error("Set PRAAT_SRC to the folder of Praat's source.");
const read = (name: string) => Bun.file(join(source, "kar", name)).text();
const [table, names] = await Promise.all([read("longchar.cpp"), read("UnicodeData.h")]);
const points = new Map([...names.matchAll(/^\s*#define\s+(UNICODE_\w+)\s+.*?(?:0x|')([0-9A-Fa-f]+)/gm)].map((m) => [m[1]!, parseInt(m[2]!, 16)]));

const codes: [code: string, symbol: string][] = [];
const unknown: string[] = [];
for (const [, first, second, name] of table.matchAll(/^\{\s*'(\\?.)',\s*'(\\?.)',[^\n]*,\s*(\w+)\s*\}[^}\n]*$/gm)) {
  const code = `${first!.at(-1)}${second!.at(-1)}`;
  const point = points.get(name!);
  // The first line of the table, the space, stands for "no such code".
  if (code === "  " || code === "00") continue;
  if (point === undefined) unknown.push(`${code} ${name}`);
  else codes.push([code, String.fromCodePoint(point)]);
}
await Bun.write(
  join(import.meta.dir, "../src/labels/codes.generated.ts"),
  `// Made by scripts/praat-codes.ts from Praat's kar/longchar.cpp (Paul Boersma, GPL 3 or later). In Praat's order: of two codes for a symbol, the last is written.\nexport const CODES: readonly (readonly [code: string, symbol: string])[] = [\n${codes.map((c) => `  ${JSON.stringify(c)},`).join("\n")}\n];\n`,
);
console.log(`${codes.length} codes`, unknown.length ? `without a character: ${unknown.join(", ")}` : "");
