// One adapter per recogniser: load() fetches everything it needs, run(samples at 16 kHz) gives { text, words?, readings? }.
import { kaldi, nemo } from "./features.js";

const bytes = async (url) => {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return new Uint8Array(await r.arrayBuffer());
};
const text = async (url) => new TextDecoder().decode(await bytes(url));

async function tinyasr(pack, lang, beam = 4) {
  const module = await WebAssembly.compile(await bytes("/target/wasm32-unknown-unknown/release/tinyasr_web.wasm"));
  const x = (await WebAssembly.instantiate(module, { env: { now: () => performance.now() / 1000 } })).exports;
  const put = (b) => {
    const p = x.tinyasr_alloc(b.length);
    new Uint8Array(x.memory.buffer).set(b, p);
    return p;
  };
  const str = (s) => put(new TextEncoder().encode(s + "\0"));
  const read = (p) => {
    const m = new Uint8Array(x.memory.buffer);
    let e = p;
    while (m[e]) e++;
    return new TextDecoder().decode(m.subarray(p, e));
  };
  const error = x.tinyasr_alloc(512);
  const [asr, vad] = await Promise.all([bytes(`/models/tinyasr/${pack}.tzf`), bytes("/models/tinyasr/silero_vad.onnx")]);
  const [a, v] = [put(asr), put(vad)];
  const models = x.tinyasr_load(a, asr.length, v, vad.length, error, 512);
  if (!models) throw new Error(read(error));
  x.tinyasr_dealloc(a, asr.length);
  x.tinyasr_dealloc(v, vad.length);
  const code = str(lang);
  return {
    heap: () => x.memory.buffer.byteLength,
    run(samples) {
      const f = x.tinyasr_file_new(models, code, beam, error, 512);
      if (!f) throw new Error(read(error));
      const p = put(new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength));
      x.tinyasr_file_push(f, p, samples.length);
      x.tinyasr_dealloc(p, samples.byteLength);
      x.tinyasr_file_finish(f);
      const words = [];
      for (let r; (r = x.tinyasr_file_next(f)); ) words.push(...JSON.parse(read(r)));
      x.tinyasr_file_free(f);
      return { text: words.map((w) => w.text).join(" "), words };
    },
  };
}

async function whistle(timestamps = 0) {
  // Its loader looks beside the page and takes no other place.
  const source = (await text("/models/whistle/cactus.js")).replace('locateFile("cactus.wasm")', '"/models/whistle/cactus.wasm"');
  const create = new Function(`${source}; return createCactus;`)();
  const m = await create();
  const weights = await bytes("/models/whistle/whistle.cact");
  const p = m._malloc(weights.length);
  m.HEAPU8.set(weights, p);
  if (m._cactus_load.length === 3 ? m._cactus_load(p, weights.length, 0) < 0 : m._cactus_load(p, BigInt(weights.length)) < 0) throw new Error("whistle: load");
  const language = m._malloc(8), out = m._malloc(1 << 16);
  m.HEAPU8.set(new TextEncoder().encode("en\0"), language);
  return {
    heap: () => m.HEAPU8.length,
    run(samples) {
      const q = m._malloc(samples.byteLength);
      m.HEAPU8.set(new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength), q);
      const n = m._cactus_transcribe(q, samples.length, language, 0, timestamps, out, 1 << 16);
      m._free(q);
      let e = out;
      while (m.HEAPU8[e]) e++;
      const raw = new TextDecoder().decode(m.HEAPU8.slice(out, e));
      if (n < 0) throw new Error(`whistle: ${n} ${raw}`);
      const r = JSON.parse(raw);
      return { text: r.text ?? "", words: r.words?.map((w) => ({ text: w.word, start: w.start, end: w.end, p: w.probability })) };
    },
  };
}

const T = "/npm/node_modules/@huggingface/transformers";
async function transformers(model, device = "wasm") {
  const { pipeline, env } = await import(`${T}/dist/transformers.min.js`);
  env.allowRemoteModels = false;
  env.allowLocalModels = true;
  env.useBrowserCache = false;
  env.localModelPath = "/models/hf/";
  env.backends.onnx.wasm.numThreads = 1;
  env.backends.onnx.wasm.wasmPaths = `${T}/node_modules/onnxruntime-web/dist/`;
  const p = await pipeline("automatic-speech-recognition", model, { dtype: "q8", device });
  const whisper = model.startsWith("whisper");
  return {
    async run(samples) {
      // moonshine: at most 6.5 tokens per second, as its authors use it, to stop endless repetition
      const o = whisper ? {} : { max_new_tokens: Math.max(6, Math.ceil((samples.length / 16000) * 6.5)) };
      return { text: (await p(samples, o)).text };
    },
  };
}

async function ort() {
  const o = await import("/npm/node_modules/onnxruntime-web/dist/ort.wasm.min.mjs");
  o.env.wasm.numThreads = 1;
  o.env.wasm.wasmPaths = "/npm/node_modules/onnxruntime-web/dist/";
  return o;
}
const tokens = async (url) => (await text(url)).trimEnd().split("\n").map((l) => l.slice(0, l.lastIndexOf(" ")));
const spell = (ids, names) => ids.map((i) => names[i]).join("").replaceAll("▁", " ").trim();

async function conformer() {
  const o = await ort(), dir = "/models/conformer-ctc-small/";
  const s = await o.InferenceSession.create(await bytes(dir + "model.int8.onnx"));
  const names = await tokens(dir + "tokens.txt");
  return {
    async run(samples) {
      const { data, frames } = nemo(samples);
      const r = await s.run({ audio_signal: new o.Tensor("float32", data, [1, 80, frames]), length: new o.Tensor("int64", BigInt64Array.of(BigInt(frames)), [1]) });
      const [, n, v] = r.logprobs.dims, p = r.logprobs.data, ids = [];
      for (let t = 0, last = v - 1; t < n; t++) {
        let best = 0;
        for (let k = 1; k < v; k++) if (p[t * v + k] > p[t * v + best]) best = k;
        if (best !== last && best !== v - 1) ids.push(best);
        last = best;
      }
      return { text: spell(ids, names) };
    },
  };
}

async function zipformer() {
  const o = await ort(), dir = "/models/zipformer-small/";
  const [e, d, j] = await Promise.all(["encoder", "decoder", "joiner"].map(async (n) => o.InferenceSession.create(await bytes(`${dir}${n}-epoch-99-avg-1.int8.onnx`))));
  const names = await tokens(dir + "tokens.txt");
  return {
    async run(samples) {
      const padded = new Float32Array(samples.length + 4800); // it drops words at the very end without some silence
      padded.set(samples);
      const { data, frames } = kaldi(padded);
      const enc = (await e.run({ x: new o.Tensor("float32", data, [1, frames, 80]), x_lens: new o.Tensor("int64", BigInt64Array.of(BigInt(frames)), [1]) })).encoder_out;
      const [, n, dim] = enc.dims, ids = [0, 0];
      const predict = async () => (await d.run({ y: new o.Tensor("int64", BigInt64Array.from(ids.slice(-2), BigInt), [1, 2]) })).decoder_out;
      let dec = await predict();
      for (let t = 0; t < n; t++) {
        const l = (await j.run({ encoder_out: new o.Tensor("float32", enc.data.slice(t * dim, (t + 1) * dim), [1, dim]), decoder_out: dec })).logit.data;
        let best = 0;
        for (let k = 1; k < l.length; k++) if (l[k] > l[best]) best = k;
        if (best) {
          ids.push(best);
          dec = await predict();
        }
      }
      return { text: spell(ids.slice(2), names).toLowerCase() };
    },
  };
}

async function sanoasr() {
  const { RatnaEngine } = await import("/models/sanoasr/engine.js"); // its demo page, whose own notes leave the terms of this runtime open
  const weights = await bytes("/models/sanoasr/sanoasr-5m.i8.rtw");
  const e = await RatnaEngine.create(weights);
  return {
    heap: () => e.m.HEAPU8.byteLength,
    run(samples) {
      e.m.HEAPF32.set(samples, e.audio >>> 2);
      return { text: e.text(e.m._ratna_decode_full, e.ctx, e.audio, samples.length).toLowerCase() };
    },
  };
}

export const candidates = {
  "tinyasr": () => tinyasr("en-ru-uk", "en"),
  "tinyasr-greedy": () => tinyasr("en-ru-uk", "en", 1),
  "tinyasr-es": () => tinyasr("en-es-it-pt", "en"),
  "whistle": () => whistle(),
  "whistle-times": () => whistle(1),
  "moonshine-tiny": () => transformers("moonshine-tiny-ONNX"),
  "moonshine-base": () => transformers("moonshine-base-ONNX"),
  "whisper-tiny.en": () => transformers("whisper-tiny.en"),
  "whisper-base.en": () => transformers("whisper-base.en"),
  "moonshine-base-webgpu": () => transformers("moonshine-base-ONNX", "webgpu"),
  "whisper-base.en-webgpu": () => transformers("whisper-base.en", "webgpu"),
  "conformer-ctc-small": conformer,
  "zipformer-small": zipformer,
  "sanoasr-5m": sanoasr,
};
