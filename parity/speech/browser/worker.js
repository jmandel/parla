import { candidates } from "./candidates.js";
let recogniser;

/** 16-bit mono WAV files, as get_testsets.py writes them. */
async function wav(url) {
  const b = await (await fetch(url)).arrayBuffer();
  const v = new DataView(b);
  let at = 12;
  while (v.getUint32(at) !== 0x64617461) at += 8 + v.getUint32(at + 4, true);
  return Float32Array.from(new Int16Array(b, at + 8, v.getUint32(at + 4, true) >> 1), (s) => s / 32768);
}

onmessage = async ({ data: { id, call, name, url, seconds } }) => {
  try {
    if (call === "load") {
      const t = performance.now();
      recogniser = await candidates[name]();
      postMessage({ id, ms: performance.now() - t });
    } else {
      let samples = await wav(url);
      if (seconds) samples = Float32Array.from({ length: seconds * 16000 }, (_, i) => samples[i % samples.length]);
      const t = performance.now();
      const r = await recogniser.run(samples);
      postMessage({ id, ms: performance.now() - t, heap: recogniser.heap?.(), ...r });
    }
  } catch (e) {
    postMessage({ id, error: String(e?.stack ?? e) });
  }
};
