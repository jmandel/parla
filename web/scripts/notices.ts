// Writes public/licences.txt: the notices of everything the site ships that others made. Run it after changing
// dependencies: bun scripts/notices.ts. Needs cargo and bun install.
//
// Rust packages: those compiled into the WebAssembly modules (packages here that are a cdylib). Npm packages: the
// dependencies in package.json and what they need. Code translated by hand is listed in notices/ported.txt.
import { $ } from "bun";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const web = join(import.meta.dir, "..");
const root = join(web, "..");

interface Package {
  name: string;
  version: string;
  licence: string;
  source: string;
  folder: string;
}
const packages: Package[] = [];

const metadata = await $`cargo metadata --format-version 1 --locked --filter-platform wasm32-unknown-unknown`.cwd(root).json();
const own = new Set<string>(metadata.workspace_members);
const shipped = metadata.packages.filter((p: any) => own.has(p.id) && p.targets.some((t: any) => t.crate_types.includes("cdylib")));
const flags = shipped.flatMap((p: any) => ["-p", p.name]);
const tree = await $`cargo tree --locked ${flags} --target wasm32-unknown-unknown -e normal,no-proc-macro --prefix none -f ${"{p}"}`.cwd(root).text();
const used = new Set(tree.split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")));
// Those without a source are in third_party and have their notice in notices/ported.txt.
for (const p of metadata.packages) {
  if (own.has(p.id) || !p.source || !used.has(`${p.name} v${p.version}`)) continue;
  const source = `https://crates.io/crates/${p.name}/${p.version}`;
  packages.push({ name: p.name, version: p.version, licence: p.license, source, folder: join(p.manifest_path, "..") });
}

const read = (folder: string) => JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
const waiting = Object.keys(read(web).dependencies);
for (const name of waiting) {
  const folder = join(web, "node_modules", name);
  const p = read(folder);
  packages.push({ name, version: p.version, licence: p.license, source: `https://www.npmjs.com/package/${name}/v/${p.version}`, folder });
  waiting.push(...Object.keys(p.dependencies ?? {}).filter((n) => !waiting.includes(n)));
}

/** The text of the licence. Where there is a choice, MIT. */
function text({ name, licence, folder }: Package): string {
  const files = readdirSync(folder).filter((f) => /^(licen[cs]e|copying|notice)/i.test(f));
  const mit = licence.includes(" OR ") && files.filter((f) => /mit/i.test(f));
  const chosen = mit && mit.length ? mit : files;
  if (!chosen.length) throw new Error(`${name} (${licence}) has no licence file`);
  return chosen.sort().map((f) => readFileSync(join(folder, f), "utf8").replace(/\r/g, "").replace(/[ \t]+$/gm, "").trim()).join("\n\n");
}

const groups = new Map<string, Package[]>();
for (const p of packages.sort((a, b) => (a.name < b.name ? -1 : 1))) {
  const licence = text(p);
  groups.set(licence, [...(groups.get(licence) ?? []), p]);
}

const heading = (title: string) => `${title}\n${"=".repeat(title.length)}\n`;
const parts = [
  `Parla is free software under the GNU General Public License, version 3 or later. Its source code is at
https://github.com/jmandel/parla. This file has the notices of the software by others that the site contains.
The sources and licences of the sample recordings are in samples/LICENSES.md.\n`,
  readFileSync(join(import.meta.dir, "notices/ported.txt"), "utf8"),
  heading("Packages"),
  "The source code of each version is at the address given. All are used unchanged.\n",
  readFileSync(join(import.meta.dir, "notices/rust.txt"), "utf8"),
  ...[...groups].map(
    ([licence, list]) => `${"-".repeat(80)}\n${list.map((p) => `${p.name} ${p.version} (${p.licence}), ${p.source}`).join("\n")}\n\n${licence}\n`,
  ),
];
await Bun.write(join(web, "public/licences.txt"), parts.join("\n"));
console.log(`public/licences.txt: ${packages.length} packages`);
