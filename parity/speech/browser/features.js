// Log mel spectra as the two toolkits compute them: 25 ms windows every 10 ms at 16 kHz, 80 bands.
const N = 512;

function fftPower(re, out) {
  const im = new Float64Array(N);
  for (let i = 1, j = 0; i < N; i++) {
    let bit = N >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) [re[i], re[j]] = [re[j], re[i]];
  }
  for (let len = 2; len <= N; len <<= 1) {
    const a = (-2 * Math.PI) / len;
    for (let k = 0; k < len / 2; k++) {
      const c = Math.cos(a * k), s = Math.sin(a * k);
      for (let i = k; i < N; i += len) {
        const j = i + len / 2;
        const r = re[j] * c - im[j] * s, t = re[j] * s + im[j] * c;
        re[j] = re[i] - r; im[j] = im[i] - t; re[i] += r; im[i] += t;
      }
    }
  }
  for (let k = 0; k <= N / 2; k++) out[k] = re[k] * re[k] + im[k] * im[k];
}

function bands(toMel, fromMel, low, high, weight) {
  const m = Array.from({ length: 82 }, (_, i) => toMel(low) + ((toMel(high) - toMel(low)) * i) / 81);
  return Array.from({ length: 80 }, (_, b) => {
    const w = [];
    for (let k = 0; k <= N / 2; k++) {
      const v = weight(m, b, (k * 16000) / N, toMel, fromMel);
      if (v > 0) w.push([k, v]);
    }
    return w;
  });
}

const htk = (f) => 1127 * Math.log(1 + f / 700);
const slaney = (f) => (f < 1000 ? (f * 3) / 200 : 15 + Math.log(f / 1000) / (Math.log(6.4) / 27));
const unslaney = (m) => (m < 15 ? (m * 200) / 3 : 1000 * Math.exp(((m - 15) * Math.log(6.4)) / 27));

const kaldiBands = bands(htk, null, 20, 7600, (m, b, f, mel) => {
  const x = mel(f);
  return x <= m[b] || x >= m[b + 2] ? 0 : x <= m[b + 1] ? (x - m[b]) / (m[b + 1] - m[b]) : (m[b + 2] - x) / (m[b + 2] - m[b + 1]);
});
const nemoBands = bands(slaney, unslaney, 0, 8000, (m, b, f, _, hz) => {
  const [l, c, h] = [hz(m[b]), hz(m[b + 1]), hz(m[b + 2])];
  return Math.max(0, Math.min((f - l) / (c - l), (h - f) / (h - c))) * (2 / (h - l));
});

const project = (power, filters, out, at, stride, floor, add) => {
  for (let b = 0; b < 80; b++) {
    let s = 0;
    for (const [k, w] of filters[b]) s += w * power[k];
    out[at + b * stride] = Math.log(Math.max(s, floor) + add);
  }
};

/** Kaldi's fbank as lhotse and sherpa use it: frames x 80, row by row. */
export function kaldi(x) {
  const T = Math.floor((x.length + 80) / 160);
  const out = new Float32Array(T * 80), power = new Float64Array(N / 2 + 1);
  for (let t = 0; t < T; t++) {
    const f = new Float64Array(N), start = t * 160 + 80 - 200;
    let mean = 0;
    for (let i = 0; i < 400; i++) {
      let j = start + i;
      while (j < 0 || j >= x.length) j = j < 0 ? -j - 1 : 2 * x.length - 1 - j;
      f[i] = x[j];
      mean += f[i] / 400;
    }
    for (let i = 0; i < 400; i++) f[i] -= mean;
    for (let i = 399; i > 0; i--) f[i] -= 0.97 * f[i - 1];
    f[0] *= 0.03;
    for (let i = 0; i < 400; i++) f[i] *= (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / 399)) ** 0.85;
    fftPower(f, power);
    project(power, kaldiBands, out, t * 80, 1, 1.1920929e-7, 0);
  }
  return { data: out, frames: T };
}

/** NeMo's preprocessor with normalisation per band: 80 x frames. */
export function nemo(x) {
  const T = Math.floor(x.length / 160) + 1;
  const out = new Float32Array(T * 80), power = new Float64Array(N / 2 + 1);
  for (let t = 0; t < T; t++) {
    const f = new Float64Array(N), start = t * 160 - 200;
    for (let i = 0; i < 400; i++) {
      const j = start + i;
      const v = j > 0 && j < x.length ? x[j] - 0.97 * x[j - 1] : j === 0 ? x[0] : 0;
      f[i] = v * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / 399));
    }
    fftPower(f, power);
    project(power, nemoBands, out, t, T, 0, 2 ** -24);
  }
  for (let b = 0; b < 80; b++) {
    const row = out.subarray(b * T, (b + 1) * T);
    const mean = row.reduce((a, v) => a + v, 0) / T;
    const sd = Math.sqrt(row.reduce((a, v) => a + (v - mean) ** 2, 0) / Math.max(1, T - 1)) + 1e-5;
    for (let t = 0; t < T; t++) row[t] = (row[t] - mean) / sd;
  }
  return { data: out, frames: T };
}
