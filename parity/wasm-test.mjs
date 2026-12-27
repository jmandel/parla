// Runs a Rust test binary compiled to wasm32-unknown-unknown, the target of the web app: see README.md.
// It gives the tests access to files; the other side is in crates/praatrs-core/tests/common/mod.rs.
import { readFileSync, readdirSync, statSync } from "node:fs";

let memory;
let opened;
const bytes = (at, length) => new Uint8Array(memory.buffer, at, length);
const text = (at, length) => new TextDecoder().decode(bytes(at, length));

const host = {
  open(path, length) {
    try {
      const name = text(path, length);
      opened = statSync(name).isDirectory()
        ? new TextEncoder().encode(readdirSync(name).join("\n"))
        : readFileSync(name);
      return opened.length;
    } catch {
      return -1;
    }
  },
  copy: (to) => bytes(to, opened.length).set(opened),
  write: (at, length) => console.log(text(at, length)),
};

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), { host });
memory = instance.exports.memory;
try {
  process.exitCode = instance.exports.main(0, 0);
  console.log(process.exitCode === 0 ? "passed" : "failed");
} catch (error) {
  // A panic stops the whole binary. The names in the trace tell which test it was.
  console.error(error);
  process.exitCode = 1;
}
