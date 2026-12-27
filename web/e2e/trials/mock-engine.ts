// A stand-in for the engine, for tests of the page alone: plausible numbers from formulas, no analysis. Never part of the site.
import type { SessionFolder } from "../../src/files";
import { findSessions } from "../../src/trials/engine/folder";
import {
  CancelledError, type Doubt, type Fix, type Measurement, type Planted, type Progress, type Review, type SessionInfo, SeveralSessionsError, type Settings, type TrialSettings, type TrialSketch,
  type TrialView, type Tracks, type TrialsEngine, type VowelSettings,
} from "../../src/trials/engine/types";

const RATE = 16000;
const WORDS = [["bed", "EH", 640, 1900], ["dead", "EH", 630, 1950], ["head", "EH", 650, 1880], ["bad", "AE", 820, 1750], ["dad", "AE", 810, 1780], ["bid", "IH", 470, 2150]] as const;
const COUNT = 270;
const noise = (n: number) => {
  const x = Math.sin(n * 127.1) * 43758.5453;
  return x - Math.floor(x);
};

interface Truth {
  word: string;
  vowel: string;
  f1: number;
  f2: number;
  onset: number;
  offset: number;
  duration: number;
  fault: "jump" | "edges" | "missing" | "unlike" | "silent" | "quiet" | null;
}
const truth = (trial: number): Truth => {
  const [word, vowel, f1, f2] = WORDS[Math.floor(noise(trial * 7) * WORDS.length)]!;
  const onset = 0.35 + 0.25 * noise(trial + 0.3);
  const r = noise(trial * 3.7);
  return {
    word, vowel, f1: f1 * (0.94 + 0.12 * noise(trial * 1.3)), f2: f2 * (0.96 + 0.08 * noise(trial * 2.1)), onset, offset: onset + 0.18 + 0.12 * noise(trial * 5.1), duration: 1.5,
    fault: trial === 45 ? "silent" : trial === 90 ? "quiet" : trial % 9 === 0 ? (r < 0.4 ? "jump" : r < 0.7 ? "edges" : r < 0.85 ? "missing" : "unlike") : null,
  };
};
const loudOf = (x: Truth) => (x.fault === "silent" ? 0 : x.fault === "quiet" ? 0.06 : 1);
const trials = Array.from({ length: COUNT }, (_, i) => i + 1);
const vowelsOf = (t: number) => truth(t).vowel;

const settingsOf = (s: Settings, t: number): VowelSettings & TrialSettings => ({ ...s.vowels[vowelsOf(t)]!, ...s.trials[t] });

function tracksOf(t: number, s: VowelSettings, orders: number[]): Tracks {
  const x = truth(t);
  const dx = 0.003;
  const nx = Math.floor((x.duration - 0.08) / dx);
  const make = (f: (time: number, order: number, i: number) => number) => {
    const out = new Float32Array(nx * orders.length);
    orders.forEach((o, r) => {
      for (let i = 0; i < nx; i++) {
        const time = 0.04 + i * dx;
        const quiet = x.fault === "silent" || (x.fault === "quiet" && s.threshold > 0.01) || time < x.onset - 0.03 || time > x.offset + 0.05 || (x.fault === "missing" && s.threshold > 0.01 && Math.abs(time - (x.onset + 0.06)) < 0.012);
        out[r * nx + i] = quiet ? NaN : f(time, o, i);
      }
    });
    return out;
  };
  const wobble = (i: number, k: number) => 12 * (noise(i * k + t) - 0.5);
  const jumps = (time: number, o: number) => (x.fault === "jump" && s.preemph < 0.3 && time > x.offset - 0.07) || (o >= 13 && noise(Math.floor(time * 40) + t) < 0.25);
  return {
    axis: { xmin: 0, xmax: x.duration, nx, dx, x1: 0.04 }, orders,
    f1: make((time, o, i) => x.f1 * (1 - 0.1 * Math.abs(time - (x.onset + x.offset) / 2) * 5) * (o <= 8 ? 1.12 : 1) + wobble(i, 3)),
    f2: make((time, o, i) => (jumps(time, o) ? 0.55 * (x.f1 + x.f2) : x.f2) * (1 + (time - x.onset) * 0.1) + 2 * wobble(i, 5)),
    f3: make((_, o, i) => (o <= 8 ? NaN : 2850 + 3 * wobble(i, 7))),
  };
}

function measure(t: number, s: Settings, tracks: Tracks): Measurement {
  const x = truth(t);
  const own = settingsOf(s, t);
  const set = own.onset !== undefined && own.offset !== undefined;
  const onset = own.onset ?? x.onset - 0.01;
  const offset = own.offset ?? x.offset + (x.fault === "edges" ? 0.05 : 0.01);
  const middle = (v: Float32Array) => {
    const row = Math.max(0, tracks.orders.indexOf(own.nlpc)) * tracks.axis.nx;
    const quarter = (offset - onset) / 4;
    const all = [...v.subarray(row, row + tracks.axis.nx)].filter((hz, i) => {
      const time = tracks.axis.x1 + i * tracks.axis.dx;
      return !Number.isNaN(hz) && time >= onset + quarter && time <= offset - quarter;
    }).sort((a, b) => a - b);
    return all.length ? all[all.length >> 1]! : null;
  };
  const { nlpc, threshold, preemph, window } = own;
  if (!set && (x.fault === "silent" || (x.fault === "quiet" && threshold > 0.01))) {
    return { trial: t, bad: !!own.bad, onset: null, offset: null, edges: "threshold", duration: null, f1: null, f2: null, f0: null, used: { nlpc, threshold, preemph, window }, check: own.bad ? "bad" : "nanF" };
  }
  return {
    trial: t, bad: !!own.bad, onset, offset, edges: set ? "set" : "threshold", duration: offset - onset, f1: middle(tracks.f1), f2: middle(tracks.f2), f0: 200,
    used: { nlpc, threshold, preemph, window }, check: own.bad ? "bad" : null,
  };
}

function doubtsOf(t: number, s: Settings): Doubt[] {
  const x = truth(t);
  const own = settingsOf(s, t);
  if (x.fault === "jump" && own.preemph < 0.3) return [{ kind: "jump", reason: "F2 jumps by 640 Hz inside the vowel", confidence: 0.7 }];
  if (x.fault === "edges" && own.offset === undefined) return [{ kind: "edges", reason: "The vowel ends 50 ms after the voice", confidence: 0.4 }];
  if (x.fault === "missing" && own.threshold > 0.01) return [{ kind: "missing", reason: "No formants in 24 ms of the vowel", confidence: 0.6 }];
  if (x.fault === "silent") return [{ kind: "missing", reason: "No speech found; probably no response", confidence: 0.98 }];
  if (x.fault === "quiet" && own.threshold > 0.01) return [{ kind: "missing", reason: "Too quiet for the amplitude threshold, so no vowel was found", confidence: 0.98 }];
  if (x.fault === "unlike") return [{ kind: "unlike", reason: `Unlike the other repetitions of ${x.word}`, confidence: 0.3 }];
  return [];
}

function fixesOf(t: number, s: Settings): Fix[] {
  const x = truth(t);
  const { bad: _, checked: __, ...own } = s.trials[t] ?? {};
  const options: [Fix["kind"], string, TrialSettings][] = !doubtsOf(t, s).length ? []
    : x.fault === "jump" ? [["preemph", "Pre-emphasis 0.4: no jump, F2 as in the other trials", { ...own, preemph: 0.4 }], ["edges", "Vowel ends 70 ms earlier, before the jump", { ...own, onset: x.onset, offset: x.offset - 0.07 }]]
    : x.fault === "edges" ? [["edges", "Vowel ends where the voice ends", { ...own, onset: x.onset, offset: x.offset }]]
    : x.fault === "silent" ? []
    : x.fault === "missing" || x.fault === "quiet" ? [["threshold", "Amplitude threshold 0.005: no gap", { ...own, threshold: 0.005 }]]
    : [["bad", "Mark as bad: probably another word", { ...own, bad: true }]];
  return options.map(([kind, reason, settings], i) => {
    const after = { ...s, trials: { ...s.trials, [t]: settings } };
    const tracks = tracksOf(t, settingsOf(after, t), [settingsOf(after, t).nlpc]);
    return { kind, reason, resolves: kind !== "bad" && !doubtsOf(t, after).length, settings, measurement: measure(t, after, tracks), tracks, score: 1 - i / 10 };
  });
}

function soundOf(t: number): Float32Array {
  const x = truth(t);
  const out = new Float32Array(x.duration * RATE);
  for (let i = 0; i < out.length; i++) {
    const time = i / RATE;
    const u = Math.min((time - x.onset) / 0.02, (x.offset + 0.03 - time) / 0.04, 1) * loudOf(x);
    out[i] = 0.002 * (noise(i) - 0.5) + (u > 0 ? 0.25 * u * (0.5 * Math.sin(2 * Math.PI * 200 * time) + 0.3 * Math.sin(2 * Math.PI * x.f1 * time) + 0.2 * Math.sin(2 * Math.PI * x.f2 * time)) : 0);
  }
  return out;
}

export function mockEngine({ delay = 4 } = {}): TrialsEngine {
  let progress: Progress = { analysed: 0, total: 0, vowelsDone: [] };
  let listener: (p: Progress) => void = () => {};
  let sketchListener: (s: TrialSketch[]) => void = () => {};
  let sketched: TrialSketch[] = [];
  let previews = 0;
  let reviews = 0;
  let run = 0;
  const wait = () => new Promise<void>((r) => setTimeout(r, delay));
  const viewOf = (t: number, s: Settings): TrialView => {
    const own = settingsOf(s, t);
    const x = truth(t);
    const tracks = tracksOf(t, own, [own.nlpc]);
    return {
      measurement: measure(t, s, tracks), tracks, doubts: doubtsOf(t, s), fixes: fixesOf(t, s), sound: { from: x.onset - 0.1, to: x.offset + 0.15 },
      amplitude: { axis: { xmin: 0, xmax: x.duration, nx: 0, dx: 0.001, x1: 0 }, values: new Float32Array(0) },
    };
  };
  return {
    async open(folder: SessionFolder, options): Promise<SessionInfo> {
      const found = findSessions((await folder.list()).map((f) => f.path));
      if (found.length > 1 && options?.session === undefined) throw new SeveralSessionsError(found);
      const mine = ++run;
      sketched = [];
      progress = { analysed: 0, total: COUNT, vowelsDone: [] };
      const vowels = ["EH", "AE", "IH"];
      void (async () => {
        for (let from = 0; from < COUNT; from += 30) {
          await wait();
          if (mine !== run) return;
          const some = trials.slice(from, from + 30).map((t) => {
            const x = truth(t);
            const peaks = Float32Array.from({ length: 120 }, (_, i) => {
              const time = x.onset - 0.1 + ((x.offset - x.onset + 0.25) * (i >> 1)) / 60;
              const u = Math.max(0.01, Math.min((time - x.onset) / 0.02, (x.offset + 0.03 - time) / 0.04, 1)) * 0.2 * Math.max(0.01, loudOf(x));
              return (i % 2 ? 1 : -1) * u * (0.7 + 0.3 * noise(t + (i >> 1)));
            });
            return { trial: t, sound: { from: x.onset - 0.1, to: x.offset + 0.15 }, peaks };
          });
          sketched = [...sketched, ...some];
          sketchListener(some);
          progress = { analysed: Math.min(COUNT, from + 30), total: COUNT, vowelsDone: from + 30 >= COUNT ? vowels : [] };
          listener(progress);
        }
      })();
      const vowel: VowelSettings = { nlpc: 13, threshold: 0.0271, preemph: 0, window: "more narrowband" };
      return {
        name: options?.session || "sp000", participant: "sp000", experiment: "mock", date: null, voice: "female", sampleRate: RATE, source: "data.mat", simulated: "numbers from formulas, for tests",
        trials: trials.map((t) => ({ trial: t, word: truth(t).word, vowel: vowelsOf(t), duration: truth(t).duration, problem: t === 200 ? "No recording" : null })),
        vowels: vowels.map((v) => ({ vowel: v, words: WORDS.filter((w) => w[1] === v).map((w) => w[0]), trials: trials.filter((t) => vowelsOf(t) === v) })),
        warnings: [], settings: { voice: "female", vowels: Object.fromEntries(vowels.map((v) => [v, vowel])), trials: {} }, alreadyChecked: [],
      };
    },
    close: () => void run++,
    onProgress: (l) => ((listener = l), l(progress), () => {}),
    focus: () => {},
    conditions: async () => ({
      condition: trials.map((t) => (t <= 60 ? "baseline" : t <= 90 ? "ramp" : t <= 210 ? "hold" : "washout")), shift: trials.map(() => ""), shiftF1: trials.map(() => 0), shiftF2: trials.map(() => 0),
    }),
    planted: async () => trials.flatMap((t): Planted[] => {
      const x = truth(t);
      return x.fault ? [{ trial: t, what: x.fault, f1: x.f1, f2: x.f2, exclude: x.fault === "unlike" }] : [];
    }),
    onSketches: (l) => ((sketchListener = l), l(sketched), () => {}),
    samples: async (t) => (await wait(), soundOf(t)),
    spectrogram: async (t) => {
      await wait();
      const x = truth(t);
      const time = { xmin: 0, xmax: x.duration, nx: 500, dx: 0.003, x1: 0.0015 };
      const frequency = { xmin: 0, xmax: 5500, nx: 110, dx: 50, x1: 25 };
      const db = new Float32Array(time.nx * frequency.nx);
      for (let i = 0; i < time.nx; i++) {
        const s = time.x1 + i * time.dx;
        const on = Math.max(0, Math.min((s - x.onset + 0.01) / 0.02, (x.offset + 0.03 - s) / 0.04, 1)) * (x.fault === "silent" ? 0 : x.fault === "quiet" ? 0.6 : 1);
        for (let b = 0; b < frequency.nx; b++) {
          const hz = 25 + b * 50;
          const peak = (f: number, w: number) => 1 / (1 + ((hz - f) / w) ** 2);
          db[i * frequency.nx + b] = -30 + 12 * noise(i * 111 + b) + on * (50 * (peak(x.f1, 90) + 0.8 * peak(x.f2, 120) + 0.6 * peak(2850, 160) + 0.4 * peak(3900, 200)) + 12);
        }
      }
      return { time, frequency, db };
    },
    view: async (t, s) => (await wait(), viewOf(t, s)),
    preview: async (t, s) => {
      const mine = ++previews;
      await wait();
      if (mine !== previews) throw new CancelledError();
      const { measurement, tracks } = viewOf(t, s);
      return { measurement, tracks };
    },
    orders: async (t, s, orders = [7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]) => (await wait(), tracksOf(t, settingsOf(s, t), orders)),
    suggestOrder: async (vowel) => {
      await wait();
      const own = trials.filter((t) => vowelsOf(t) === vowel);
      return {
        vowel, nlpc: 10, threshold: 0.0271, reason: "Fewest jumps (2 of 90) and closest to the harmonic peaks", confidence: 0.8, examples: own.slice(0, 8), basedOn: progress.analysed >= COUNT ? own.length : 20,
        candidates: [8, 9, 10, 11, 12, 13, 14].map((nlpc) => ({ nlpc, score: 1 - Math.abs(nlpc - 10) / 10, jumps: Math.abs(nlpc - 10) / 15, jumpsF3: 0, f1: 640 - 5 * nlpc, f2: 1900 })),
      };
    },
    review: async (s): Promise<Review> => {
      const mine = ++reviews;
      await wait();
      if (mine !== reviews) throw new CancelledError();
      const queue = trials.filter((t) => t !== 200 && !s.trials[t]?.bad && !s.trials[t]?.checked).map((t) => ({ trial: t, doubts: doubtsOf(t, s), weight: 0 })).filter((q) => q.doubts.length);
      for (const q of queue) q.weight = q.doubts[0]!.confidence * (10 + noise(q.trial));
      const jumps = queue.filter((q) => q.doubts[0]!.kind === "jump").map((q) => q.trial);
      return {
        measurements: trials.map((t) => (t === 200 || t > progress.analysed ? null : measure(t, s, tracksOf(t, settingsOf(s, t), [settingsOf(s, t).nlpc])))),
        queue: queue.sort((a, b) => b.weight - a.weight),
        groups: jumps.length > 2 ? [{ id: "jump", kind: "jump", vowel: null, title: `In ${jumps.length} trials F2 jumps at the end of the vowel`, trials: jumps, remedy: { kind: "trials", reason: "Pre-emphasis 0.4 removes the jump", settings: Object.fromEntries(jumps.map((t) => [t, { ...s.trials[t], preemph: 0.4 }])) } }] : [],
        checks: {},
      };
    },
    recommended: async (s) => {
      const next = { ...s, vowels: Object.fromEntries(Object.entries(s.vowels).map(([v, x]) => [v, { ...x, nlpc: 10 }])), trials: { ...s.trials } };
      for (const t of trials) {
        const f = fixesOf(t, s)[0];
        if (f && f.kind !== "bad") next.trials[t] = f.settings;
      }
      return { settings: next, log: [] };
    },
    export: async (s, log) => [{ path: "trials/1.mat", bytes: new Uint8Array(8) }, { path: "decisions.json", bytes: new TextEncoder().encode(JSON.stringify({ settings: s, log })) }],
    exportZip: async (s, log) => new TextEncoder().encode(JSON.stringify({ settings: s, log })),
  };
}
