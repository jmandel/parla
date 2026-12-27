// Runs the comparisons with Praat and writes the largest differences into the table in about.html:
//   bun scripts/comparison.ts [--native]
// Once compiled for this computer and once to WebAssembly, as the site runs it. Stops if a comparison fails.
// With --native, leaves out WebAssembly and shows "–" in its place.
import { join } from "node:path";

const web = join(import.meta.dir, "..");
const root = join(web, "..");

/** Quantities as the tests in crates/praatrs-core/tests print them, by file. */
const ROWS: { name: string; unit: string; from: [file: string, quantity: RegExp][] }[] = [
  { name: "Voiced or voiceless", unit: "", from: [["pitch", /^voicing/]] },
  { name: "Pitch", unit: "%", from: [["pitch", /^(frequency, relative|mean$|median$|minimum$|maximum$|\d+% quantile)/]] },
  { name: "Formant frequency", unit: "%", from: [["formant", /^frequency/]] },
  { name: "Formant bandwidth", unit: "%", from: [["formant", /^bandwidth/]] },
  { name: "Intensity", unit: "dB", from: [["intensity", /dB$/]] },
  { name: "Harmonicity (HNR)", unit: "dB", from: [["harmonicity", /^(mean )?harmonicity/]] },
  { name: "Spectrogram", unit: "dB", from: [["spectrogram", /dB$/]] },
  { name: "Spectrum", unit: "dB", from: [["spectrum", /^spectrum, dB/]] },
  { name: "Long-term average spectrum", unit: "dB", from: [["ltas", /dB$/]] },
  { name: "Times of glottal pulses", unit: "ms", from: [["voice", /^pulse time/]] },
  { name: "Jitter, shimmer, H1−H2", unit: "%", from: [["voice", /^jitter, shimmer/]] },
  { name: "CPPS", unit: "dB", from: [["cepstrum", /^(CPPS|prominence)/]] },
  { name: "Samples after changing pitch and duration", unit: "% of full scale", from: [["manipulation", /^samples/]] },
];
/** From what the tests print: fractions and seconds. */
const FACTOR: Record<string, number> = { "%": 100, "% of full scale": 100, ms: 1000 };

type Results = Map<string, { count: number; worst: number }>;

async function run(target: string[]): Promise<Results> {
  const command = ["cargo", "test", "--locked", "-p", "praatrs-core", ...target, "--", "--nocapture"];
  const env = { ...process.env, CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER: `node ${join(root, "parity/wasm-test.mjs")}` };
  const process_ = Bun.spawn(["sh", "-c", '"$@" 2>&1', "sh", ...command], { cwd: root, env, stdout: "pipe", timeout: 900_000 });
  const text = await new Response(process_.stdout).text();
  if ((await process_.exited) !== 0) {
    console.error(text.slice(-4000));
    throw new Error(`failed: ${command.join(" ")}`);
  }
  const results: Results = new Map();
  let file = "";
  for (const line of text.split("\n")) {
    file = line.match(/Running (?:tests|unittests src)\/(\w+)\.rs/)?.[1] ?? file;
    const [, quantity, count, worst] = line.match(/^(.*): (\d+) compared, largest difference (\S+) /) ?? [];
    if (!quantity) continue;
    for (const row of ROWS) {
      if (!row.from.some(([f, q]) => f === file && q.test(quantity))) continue;
      const r = results.get(row.name) ?? { count: 0, worst: 0 };
      results.set(row.name, { count: r.count + Number(count), worst: Math.max(r.worst, Number(worst)) });
    }
  }
  return results;
}

function shown(value: number, unit: string): string {
  if (value === 0) return "none";
  // Written out, rounded up to one digit, so that it is never understated.
  const v = value * (FACTOR[unit] ?? 1);
  if (v < 1e-6) return `&lt; 0.000001 ${unit}`;
  const digits = Math.ceil(-Math.log10(v));
  return `${(Math.ceil(v * 10 ** digits - 1e-9) / 10 ** digits).toFixed(digits)} ${unit}`;
}

const native = await run([]);
const wasm = process.argv.includes("--native") ? null : await run(["--target", "wasm32-unknown-unknown"]);
const lines = ROWS.map(({ name, unit }) => {
  const [a, b] = [native.get(name), wasm?.get(name)];
  if (!a || (wasm && !b)) throw new Error(`nothing printed for ${name}`);
  return `          <tr><th scope="row">${name}</th><td>${a.count.toLocaleString("en")}</td><td>${b ? shown(b.worst, unit) : "–"}</td><td>${shown(a.worst, unit)}</td></tr>`;
});
const page = join(web, "about.html");
const text = await Bun.file(page).text();
const [start, end] = ["<!-- comparison.ts -->\n", "          <!-- end -->"];
if (!text.includes(start) || !text.includes(end)) throw new Error("about.html has no place for the table");
await Bun.write(page, text.slice(0, text.indexOf(start) + start.length) + lines.join("\n") + "\n" + text.slice(text.indexOf(end)));
console.log(lines.join("\n").replace(/<[^>]+>/g, " ").replace(/&lt;/g, "<"));
