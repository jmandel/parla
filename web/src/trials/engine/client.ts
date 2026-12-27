import type { SessionFolder } from "../../files/types";
import { findSessions, sessionFiles, sessionName } from "./folder";
import workerUrl from "./pkg/worker.bundle.js" with { type: "file" };
import wasmUrl from "./pkg/praatrs_trials_wasm_bg.wasm" with { type: "file" };
import type { OpenFiles, Reply, Request } from "./protocol";
import {
  CancelledError,
  type Conditions,
  type LogEntry,
  type OpenOptions,
  type OrderSuggestion,
  type OutputFile,
  type Planted,
  type Progress,
  type Review,
  type SessionInfo,
  type Settings,
  SeveralSessionsError,
  type Tracks,
  type TrialInfo,
  type TrialSettings,
  type TrialSketch,
  type TrialsEngine,
  type TrialView,
  type VowelInfo,
  type VowelSettings,
  applyRemedy,
} from "./types";
import { zip } from "./zip";

export { findSessions } from "./folder";

/** Starts workers when a session is opened. `size` is the number of computing workers, for tests and measurements. */
export function createTrialsEngine(size = poolSize()): TrialsEngine {
  return new Client(size);
}

/** One core is left for the page; more than 8 workers cost more memory than they save time. */
const poolSize = () => Math.min(8, Math.max(1, (navigator.hardwareConcurrency || 4) - 1));

const CRASHED = "The analysis stopped because of an error in the program or because the memory of this page is full. Your decisions are kept; open the session again.";
const UNAVAILABLE = "The analysis engine could not be loaded. Check the connection and reload the page. It needs Chrome or Edge 110, Firefox 115, Safari 16.4, or later.";

/** A worker that does one call at a time. */
class Host {
  #worker: Worker | undefined;
  #running: { resolve: (value: any) => void; reject: (e: Error) => void } | undefined;
  onEvent: ((message: Reply) => void) | undefined;
  onCrash: (() => void) | undefined;

  get idle() {
    return !this.#running;
  }

  send<T>(target: Request["target"], method: string, args: unknown[], transfer: Transferable[] = []): Promise<T> {
    if (this.#running) throw new Error("The worker is busy.");
    const worker = (this.#worker ??= this.#start());
    return new Promise<T>((resolve, reject) => {
      this.#running = { resolve, reject };
      const request: Request = { wasm: new URL(wasmUrl, document.baseURI).href, target, method, args };
      worker.postMessage(request, transfer);
    });
  }

  #start(): Worker {
    const worker = new Worker(new URL(workerUrl, document.baseURI), { type: "module" });
    worker.onmessage = ({ data }: MessageEvent<Reply>) => {
      if ("value" in data) this.#settle()?.resolve(data.value);
      else if ("error" in data) this.#settle()?.reject(new Error(data.error));
      else if ("crash" in data) this.#crash(CRASHED);
      else if ("unavailable" in data) this.#crash(UNAVAILABLE);
      else this.onEvent?.(data);
    };
    worker.onerror = (e) => {
      e.preventDefault();
      this.#crash(UNAVAILABLE);
    };
    return worker;
  }

  #settle() {
    const running = this.#running;
    this.#running = undefined;
    return running;
  }

  #crash(message: string) {
    this.stop(new Error(message));
    this.onCrash?.();
  }

  stop(reason: Error) {
    this.#worker?.terminate();
    this.#worker = undefined;
    this.#settle()?.reject(reason);
  }
}

/** Calls in order for one worker that does nothing else. */
class Line {
  readonly host = new Host();
  #last: Promise<unknown> = Promise.resolve();

  call<T>(target: Request["target"], method: string, ...args: unknown[]): Promise<T> {
    const next = this.#last.then(() => this.host.send<T>(target, method, args));
    this.#last = next.catch(() => {});
    return next;
  }
}

/** What a worker does first: what a person waits for, then what the page will show next, then the analysis, then the fixes
 * of trials further down the queue. */
const enum Urgency {
  Dragging,
  Shown,
  Next,
  Analysis,
  Later,
}

interface Job {
  urgency: Urgency;
  run: (bench: Host) => Promise<void>;
  /** Only this one can do it, because it has the trial. */
  home?: Host;
  trial?: number;
}

/** What is known about a trial that has a recording. */
interface Entry {
  trial: number;
  vowel: string;
  samples: Float64Array;
  rate: number;
  home?: Host;
  state: "waiting" | "running" | "done" | "failed";
  ready: Promise<void>;
  resolve: () => void;
  reject: (e: Error) => void;
  sketch?: TrialSketch;
  /** The last view, or the one that is being made. */
  view?: { key: string; urgency: Urgency; result: Promise<TrialView> };
  /** The settings at which the desk knows it. */
  measured?: string;
}

/** A call of which only the newest matters: it waits for the one that runs and replaces one that waits. */
class Latest {
  #running = false;
  #next: { start: () => void; reject: (e: Error) => void } | undefined;

  async run<T>(work: () => Promise<T>): Promise<T> {
    if (this.#running) {
      this.#next?.reject(new CancelledError());
      await new Promise<void>((start, reject) => (this.#next = { start, reject }));
    }
    this.#running = true;
    try {
      return await work();
    } finally {
      this.#running = false;
      const next = this.#next;
      this.#next = undefined;
      next?.start();
    }
  }
}

/** One open session. */
class Work {
  readonly desk = new Line();
  readonly benches: Host[];
  readonly entries = new Map<number, Entry>();
  closed = false;
  /** Of the data, before the desk has read everything. */
  settings: Settings = { voice: null, vowels: {}, trials: {} };
  stimulus: number | null = null;
  /** For which the trials are analysed. */
  voice: Settings["voice"] = null;
  info: SessionInfo | undefined;
  vowelsFromFiles: string[] = [];
  /** Calls by a person come before the background analysis. */
  jobs: Job[] = [];
  focus: number[] = [];
  readonly latest = { view: new Latest(), preview: new Latest(), review: new Latest() };

  constructor(
    size: number,
    readonly changed: (sketch?: TrialSketch) => void,
  ) {
    this.benches = Array.from({ length: size }, () => {
      const host = new Host();
      // The trials that it had are analysed again elsewhere, except the one that did it.
      host.onCrash = () => {
        for (const e of this.entries.values()) {
          if (e.home !== host) continue;
          e.home = undefined;
          if (e.state === "done") e.state = "waiting";
        }
        this.pump();
      };
      return host;
    });
  }

  /** Whether every trial is done, or failed. */
  get state(): "analysing" | "analysed" {
    for (const e of this.entries.values()) if (e.state === "waiting" || e.state === "running") return "analysing";
    return "analysed";
  }

  close() {
    this.closed = true;
    const reason = new CancelledError();
    for (const host of [this.desk.host, ...this.benches]) host.stop(reason);
    for (const e of this.entries.values()) e.reject(reason);
    this.jobs = [];
  }

  /** Gives every idle worker something to do. */
  pump() {
    if (this.closed) return;
    for (const bench of this.benches) {
      if (!bench.idle) continue;
      const free = this.jobs.filter((j) => !j.home || j.home === bench);
      let job = free.reduce<Job | undefined>((best, j) => (best && best.urgency <= j.urgency ? best : j), undefined);
      if (!job || job.urgency > Urgency.Analysis) job = this.#analysis() ?? job;
      if (!job) continue;
      const at = this.jobs.indexOf(job);
      if (at >= 0) this.jobs.splice(at, 1);
      void job.run(bench).finally(() => this.pump());
    }
  }

  /** The most urgent trial that is not analysed. */
  #analysis(): Job | undefined {
    const waiting = (trial: number) => this.entries.get(trial)?.state === "waiting";
    let trial = this.focus.find(waiting);
    if (trial === undefined) {
      const vowel = this.entries.get(this.focus[0] ?? -1)?.vowel;
      for (const e of this.entries.values()) {
        if (e.state !== "waiting") continue;
        trial ??= e.trial;
        if (vowel === undefined) break;
        if (e.vowel === vowel) {
          trial = e.trial;
          break;
        }
      }
    }
    const entry = this.entries.get(trial ?? -1);
    return entry && { urgency: Urgency.Analysis, run: (bench) => this.#analyse(entry, bench) };
  }

  async #analyse(entry: Entry, bench: Host) {
    entry.state = "running";
    entry.home = bench;
    const { used, own, key } = this.effective(entry.trial, entry.vowel, this.settings);
    try {
      const result = await bench.send<{ sketch: TrialSketch; summary: string; measured: string }>("bench", "analyse", [
        entry.trial, entry.samples, entry.rate, `{"voice":${JSON.stringify(this.voice)},"used":${used},"own":${own},"stimulus":${this.stimulus}}`,
      ]);
      // Results are taken in once the desk has read all the files.
      await this.opened;
      if (this.closed) return;
      await Promise.all([this.desk.call("desk", "addSummary", result.summary), this.desk.call("desk", "addMeasurements", `[${result.measured}]`)]);
      entry.state = "done";
      entry.measured = key;
      entry.sketch = result.sketch;
      entry.resolve();
    } catch (e) {
      entry.state = "failed";
      entry.reject(e as Error);
    }
    if (!this.closed) this.changed(entry.sketch);
  }

  open!: () => void;
  readonly opened = new Promise<void>((resolve) => (this.open = resolve));

  add(trial: number, vowel: string, samples: Float64Array, rate: number) {
    let resolve!: () => void, reject!: (e: Error) => void;
    const ready = new Promise<void>((a, b) => ([resolve, reject] = [a, b]));
    ready.catch(() => {});
    this.entries.set(trial, { trial, vowel, samples, rate, state: "waiting", ready, resolve, reject });
    this.pump();
  }

  effective(trial: number, vowel: string, settings: Settings) {
    const v = settings.vowels[vowel] ?? { nlpc: 13, threshold: 0.0271, preemph: 0, window: "more narrowband" };
    const t = settings.trials[trial] ?? {};
    const used: VowelSettings = { nlpc: t.nlpc ?? v.nlpc, threshold: t.threshold ?? v.threshold, preemph: t.preemph ?? v.preemph, window: v.window };
    // `checked` changes no value.
    const { checked: _, ...rest } = t;
    const own = JSON.stringify(rest);
    const all = JSON.stringify(used);
    return { used: all, own, key: all + own };
  }

  /** Runs a call where the trial is, after its analysis. */
  async onTrial<T>(trial: number, urgency: Urgency, method: string, args: () => unknown[], signal?: AbortSignal): Promise<T> {
    const entry = this.#entry(trial);
    if (entry.state === "waiting" && urgency <= Urgency.Next) this.focus = [trial, ...this.focus.filter((t) => t !== trial)];
    this.pump();
    await entry.ready;
    if (this.closed || signal?.aborted) throw new CancelledError();
    return this.call(entry.home, urgency, "bench", method, () => [trial, ...args()], signal, trial);
  }

  /** A call that a worker does before its other work. */
  call<T>(home: Host | undefined, urgency: Urgency, target: Request["target"], method: string, args: () => unknown[], signal?: AbortSignal, trial?: number): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      const job: Job = {
        urgency,
        home,
        trial,
        run: async (bench) => {
          try {
            resolve(await bench.send<T>(target, method, args()));
          } catch (e) {
            reject(e as Error);
          }
        },
      };
      signal?.addEventListener("abort", () => {
        const at = this.jobs.indexOf(job);
        if (at >= 0) this.jobs.splice(at, 1);
        reject(new CancelledError());
      });
      this.jobs.push(job);
      this.pump();
    });
  }

  #entry(trial: number): Entry {
    const entry = this.entries.get(trial);
    if (!entry) throw new Error("This trial has no usable recording.");
    return entry;
  }

  /** Measures again what the desk knows at other settings than these. */
  async sync(settings: Settings) {
    if (settings.voice !== this.voice) {
      // Other orders are considered for another voice.
      this.voice = settings.voice;
      const voice = JSON.stringify(settings.voice);
      await Promise.all(
        [...this.entries.values()].map(async (e) => {
          // Those that wait are analysed for the new voice in any case.
          if (e.state === "running") await e.ready.catch(() => {});
          if (e.state !== "done") return;
          const { used } = this.effective(e.trial, e.vowel, settings);
          await this.desk.call("desk", "addSummary", await this.call<string>(e.home, Urgency.Shown, "bench", "summary", () => [e.trial, voice, used]));
          e.measured = undefined;
        }),
      );
    }
    const changed = new Map<Host, [Entry, string, string, string][]>();
    for (const e of this.entries.values()) {
      if (e.state !== "done" || !e.home) continue;
      const { used, own, key } = this.effective(e.trial, e.vowel, settings);
      if (e.measured === key) continue;
      const list = changed.get(e.home);
      if (list) list.push([e, used, own, key]);
      else changed.set(e.home, [[e, used, own, key]]);
    }
    await Promise.all(
      [...changed].map(async ([home, list]) => {
        const measured = await this.call<string>(home, Urgency.Shown, "worker", "measureAll", () => [list.map(([e, used, own]) => [e.trial, used, own])]);
        const known = this.desk.call("desk", "addMeasurements", measured);
        for (const [e, , , key] of list) e.measured = key;
        await known;
      }),
    );
  }
}

class Client implements TrialsEngine {
  #work: Work | undefined;
  #progressListeners = new Set<(p: Progress) => void>();
  #sketchListeners = new Set<(s: TrialSketch[]) => void>();
  #newSketches: TrialSketch[] = [];
  #scheduled = false;

  constructor(private readonly size: number) {}

  async open(folder: SessionFolder, options: OpenOptions = {}): Promise<SessionInfo> {
    this.close();
    const paths = (await folder.list()).map((f) => f.path);
    const sessions = findSessions(paths);
    if (sessions.length === 0) {
      const processed = paths.some((p) => /(^|\/)(expt|dataVals[^/]*)\.mat$/.test(p));
      throw new Error(
        processed
          ? "There are no recordings here, only expt.mat or dataVals.mat. The recordings are in data.mat (or temp_trials/) of the same session."
          : "No session was found here: neither expt.mat with data.mat or temp_trials/, nor recordings.",
      );
    }
    const dir = options.session ?? sessions[0]!;
    if (options.session === undefined && sessions.length > 1) throw new SeveralSessionsError(sessions);
    if (!sessions.includes(dir)) throw new Error("This session is no longer in the folder.");
    const plan = sessionFiles(paths, dir);

    const work = new Work(this.size, (sketch) => this.#changed(sketch));
    this.#work = work;
    options.signal?.addEventListener("abort", () => {
      if (this.#work === work && !work.info) this.close();
    });
    const read = (path?: string) => (path === undefined ? undefined : folder.read(path));
    const readAll = <K>(map: Map<K, string>) => Promise.all([...map].map(async ([k, path]): Promise<[K, Blob]> => [k, await folder.read(path)]));
    const recordings = await readAll(plan.recordings);
    const files: OpenFiles = {
      experiment: await read(plan.experiment),
      parameters: await read(plan.parameters),
      simulation: await read(plan.simulation),
      data: await read(plan.data),
      recordings: recordings.map(([n, blob]) => [n, plan.recordings.get(n)!.split("/").pop()!, blob]),
      trials: await readAll(plan.trials),
      grids: await readAll(plan.grids),
      tables: await Promise.all(plan.tables.map((t) => folder.read(t))),
    };
    if (work.closed) throw new CancelledError();

    // Recordings are kept until the vowels are known, which is at the end only for sound files.
    const early: { trial: number; samples: Float64Array; rate: number }[] = [];
    let fraction = 0;
    work.desk.host.onEvent = (message) => {
      if ("recording" in message) {
        early.push(message.recording);
        options.onProgress?.({ fraction, trialsFound: early.length });
      } else if ("read" in message) {
        fraction = message.read;
        options.onProgress?.({ fraction, trialsFound: early.length });
      }
    };
    const found = await work.desk.call<Omit<SessionInfo, "name" | "vowels" | "source"> & { stimulus: number | null; vowelsFromFiles: string[] }>("worker", "open", files);
    const { stimulus, vowelsFromFiles, ...rest } = found;
    const info: SessionInfo = { ...rest, name: sessionName(folder.name, dir, found.participant), vowels: vowels(found.trials), source: plan.source };
    work.info = info;
    work.settings = info.settings;
    work.voice = info.settings.voice;
    work.stimulus = stimulus;
    work.vowelsFromFiles = vowelsFromFiles;
    const byNumber = new Map(info.trials.map((t) => [t.trial, t.vowel]));
    for (const r of early) work.add(r.trial, byNumber.get(r.trial) ?? "", r.samples, r.rate);
    work.open();
    return info;
  }

  close() {
    this.#work?.close();
    this.#work = undefined;
    this.#newSketches = [];
  }

  #open(): Work {
    if (!this.#work?.info) throw new Error("No session is open.");
    return this.#work;
  }

  // ---- Progress ----

  #progress(): Progress {
    const work = this.#work;
    const entries = [...(work?.entries.values() ?? [])];
    const over = (e: { state: string }) => e.state === "done" || e.state === "failed";
    const open = new Set(entries.filter((e) => !over(e)).map((e) => e.vowel));
    return {
      analysed: entries.filter(over).length,
      total: entries.length,
      vowelsDone: work?.info ? work.info.vowels.map((v) => v.vowel).filter((v) => !open.has(v)) : [],
    };
  }

  /** Tells the listeners, at most once per frame or so. */
  #changed(sketch?: TrialSketch) {
    if (sketch) this.#newSketches.push(sketch);
    if (this.#scheduled) return;
    this.#scheduled = true;
    setTimeout(() => {
      this.#scheduled = false;
      const sketches = this.#newSketches;
      this.#newSketches = [];
      if (sketches.length > 0) for (const listener of this.#sketchListeners) listener(sketches);
      const progress = this.#progress();
      for (const listener of this.#progressListeners) listener(progress);
    }, 30);
  }

  onProgress: TrialsEngine["onProgress"] = (listener) => {
    this.#progressListeners.add(listener);
    listener(this.#progress());
    return () => this.#progressListeners.delete(listener);
  };

  onSketches: TrialsEngine["onSketches"] = (listener) => {
    const ready = [...(this.#work?.entries.values() ?? [])].flatMap((e) => (e.sketch && !this.#newSketches.includes(e.sketch) ? [e.sketch] : []));
    if (ready.length > 0) listener(ready);
    this.#sketchListeners.add(listener);
    return () => this.#sketchListeners.delete(listener);
  };

  focus: TrialsEngine["focus"] = (trial, next = []) => {
    if (this.#work) this.#work.focus = [trial, ...next];
  };

  // ---- What the files say ----

  conditions = () => this.#open().desk.call<Conditions>("desk", "conditions");
  planted = () => this.#open().desk.call<Planted[] | null>("desk", "planted");

  samples = async (trial: number) => {
    const entry = this.#open().entries.get(trial);
    if (!entry) throw new Error("This trial has no usable recording.");
    return Float32Array.from(entry.samples);
  };

  // ---- One trial ----

  spectrogram: TrialsEngine["spectrogram"] = (trial, options) => this.#open().onTrial(trial, Urgency.Shown, "spectrogram", () => [], options?.signal);

  orders: TrialsEngine["orders"] = (trial, settings, orders = Array.from({ length: 14 }, (_, i) => 7 + i)) => {
    const work = this.#open();
    const { used } = work.effective(trial, work.entries.get(trial)?.vowel ?? "", settings);
    return work.onTrial<Tracks>(trial, Urgency.Shown, "orders", () => [used, Uint32Array.from(orders)]);
  };

  preview: TrialsEngine["preview"] = (trial, settings) => {
    const work = this.#open();
    const { used, own } = work.effective(trial, work.entries.get(trial)?.vowel ?? "", settings);
    return work.latest.preview.run(() => work.onTrial(trial, Urgency.Dragging, "preview", () => [used, own]));
  };

  view: TrialsEngine["view"] = (trial, settings, options = {}) => {
    const work = this.#open();
    if (options.prefetch) return this.#view(work, trial, settings, Urgency.Next, options.signal);
    if (work.focus[0] !== trial) work.focus = [trial, ...work.focus.filter((t) => t !== trial)];
    return work.latest.view.run(() => this.#view(work, trial, settings, Urgency.Shown, options.signal));
  };

  async #view(work: Work, trial: number, settings: Settings, urgency: Urgency, signal?: AbortSignal): Promise<TrialView> {
    const entry = work.entries.get(trial);
    if (!entry) throw new Error("This trial has no usable recording.");
    const { used, own, key } = work.effective(trial, entry.vowel, settings);
    if (entry.state === "waiting") work.pump();
    await entry.ready;
    await work.sync(settings);
    if (signal?.aborted || work.closed) throw new CancelledError();
    const context = await work.desk.call<string>("desk", "context", trial, JSON.stringify(settings));
    const { doubts } = JSON.parse(context) as { doubts: TrialView["doubts"] };
    // What is usual for the speaker shifts a little with every decision; the fixes are the same as long as the doubts are.
    const now = key + doubts.map((d) => d.kind).join();
    if (entry.view?.key !== now) {
      const result = work.onTrial<TrialView>(trial, urgency, "view", () => [used, own, context]);
      entry.view = { key: now, urgency, result };
      result.catch(() => {
        if (entry.view?.result === result) entry.view = undefined;
      });
    } else if (entry.view.urgency > urgency) {
      // Someone waits for what was only prepared.
      entry.view.urgency = urgency;
      for (const job of work.jobs) if (job.trial === trial && job.urgency > urgency) job.urgency = urgency;
      work.pump();
    }
    const view = await entry.view.result;
    if (signal?.aborted) throw new CancelledError();
    return { ...view, doubts };
  }

  // ---- All trials ----

  suggestOrder: TrialsEngine["suggestOrder"] = async (vowel, settings, options) => {
    const work = this.#open();
    if (settings.voice !== work.voice) await work.sync(settings);
    const suggestion = await work.desk.call<OrderSuggestion | undefined>("desk", "suggestOrder", vowel, JSON.stringify(settings));
    if (options?.signal?.aborted) throw new CancelledError();
    if (!suggestion) throw new Error("No trial of this vowel is analysed yet.");
    return suggestion;
  };

  review: TrialsEngine["review"] = (settings, options) => {
    const work = this.#open();
    return work.latest.review.run(async () => {
      await work.sync(settings);
      if (options?.signal?.aborted || work.closed) throw new CancelledError();
      const review = await work.desk.call<Review>("desk", "review", JSON.stringify(settings));
      // The fixes of the first trials in the queue, before anyone asks.
      if (work.state === "analysed") for (const { trial } of review.queue.slice(0, PREPARED)) this.#view(work, trial, settings, Urgency.Later).catch(() => {});
      return review;
    });
  };

  recommended: TrialsEngine["recommended"] = async (settings, options) => {
    const work = this.#open();
    const stop = () => {
      if (options?.signal?.aborted || work.closed) throw new CancelledError();
    };
    await Promise.allSettled([...work.entries.values()].map((e) => e.ready));
    const log: LogEntry[] = [];
    const time = new Date().toISOString();
    const vowels = { ...settings.vowels };
    for (const { vowel } of work.info!.vowels) {
      stop();
      const before = vowels[vowel];
      const initial = work.info!.settings.vowels[vowel];
      // What a person or the files chose stays.
      if (!before || !initial || work.vowelsFromFiles.includes(vowel) || JSON.stringify(before) !== JSON.stringify(initial)) continue;
      const found = await work.desk.call<OrderSuggestion | undefined>("desk", "suggestOrder", vowel, JSON.stringify(settings));
      if (!found) continue;
      vowels[vowel] = { ...before, nlpc: found.nlpc, threshold: found.threshold };
      log.push({ time, by: "software", vowel, action: `set order ${found.nlpc} and threshold ${found.threshold}`, suggestion: found.reason });
    }
    let after: Settings = { ...settings, vowels };
    await work.sync(after);
    const first = await work.desk.call<Review>("desk", "review", JSON.stringify(after));
    for (const { kind, vowel, trials, remedy } of first.groups) {
      const all = work.info!.vowels.find((v) => v.vowel === vowel)?.trials.length ?? 0;
      if (kind !== "edges" || remedy?.kind !== "trials" || trials.length < COMMON * all) continue;
      after = applyRemedy(after, remedy);
      log.push({ time, by: "software", vowel: vowel ?? undefined, action: `set the edges of ${Object.keys(remedy.settings).length} trials`, suggestion: remedy.reason });
    }
    await work.sync(after);
    const { queue } = await work.desk.call<Review>("desk", "review", JSON.stringify(after));
    const trials: Record<number, TrialSettings> = { ...after.trials };
    await Promise.all(
      queue.map(async ({ trial }) => {
        if (settings.trials[trial]) return;
        const { fixes, measurement, doubts } = await this.view(trial, after, { prefetch: true, signal: options?.signal });
        const best = fixes[0];
        // A clipped or cut-off vowel has no value that settings could repair.
        const spoilt = doubts.some((d) => d.kind === "clipped" || d.kind === "early" || d.kind === "late" || d.kind === "noise");
        if (!best || spoilt || best.kind === "bad" || best.score < RELIABLE || best.measurement.f1 === null) return;
        trials[trial] = best.settings;
        log.push({ time, by: "software", trial, action: `applied: ${best.reason}`, suggestion: `before: F1 ${Math.round(measurement.f1 ?? NaN)}, F2 ${Math.round(measurement.f2 ?? NaN)} Hz` });
      }),
    );
    stop();
    after = { ...after, trials };
    return { settings: after, log };
  };

  // ---- Saving ----

  export: TrialsEngine["export"] = async (settings, log, options = {}) => {
    const work = this.#open();
    const info = work.info!;
    await Promise.allSettled([...work.entries.values()].map((e) => e.ready));
    await work.sync(settings);
    const now = new Date();
    const created = now.toString().slice(0, 24);
    const all = JSON.stringify(settings);
    let done = 0;
    const results = await Promise.all(
      info.trials.map(async (t) => {
        const params = await work.desk.call<Uint8Array>("desk", "trialParameters", t.trial, all);
        const { used, own } = work.effective(t.trial, t.vowel, settings);
        const usable = work.entries.get(t.trial)?.state === "done";
        const result = usable
          ? await work.onTrial<{ file: Uint8Array; row: Uint8Array }>(t.trial, Urgency.Next, "export", () => [used, own, params, created], options.signal)
          : await work.desk.call<{ file: Uint8Array; row: Uint8Array }>("desk", "emptyTrial", params, created);
        options.onProgress?.((0.95 * ++done) / info.trials.length);
        return result;
      }),
    );
    if (options.signal?.aborted) throw new CancelledError();
    const rows = results.map((r) => r.row);
    const encode = (s: string) => new TextEncoder().encode(s);
    const date = now.toISOString();
    const files: OutputFile[] = [
      ...results.map((r, i) => ({ path: `trials/${info.trials[i]!.trial}.mat`, bytes: r.file })),
      { path: "wave_viewer_params.mat", bytes: await work.desk.call<Uint8Array>("desk", "parameterFile", all, created) },
      { path: "dataVals.mat", bytes: await work.desk.call<Uint8Array>("desk", "dataValuesFile", all, rows, created) },
      { path: "trials.csv", bytes: encode(await work.desk.call<string>("desk", "table", all)) },
      { path: "decisions.json", bytes: encode(`${JSON.stringify({ software: "praatrs", saved: date, session: info.name, participant: info.participant, settings, log }, null, 1)}\n`) },
      { path: "README.txt", bytes: encode(note(info, date)) },
    ];
    options.onProgress?.(1);
    return files;
  };

  exportZip: TrialsEngine["exportZip"] = async (settings, log, options) => zip(await this.export(settings, log, options));
}

/** Trials at the head of the queue whose fixes are computed ahead. */
const PREPARED = 40;

/** Share of a vowel's trials from which "accept all recommended" applies a group's remedy for the edges. */
const COMMON = 0.1;

/** Score from which "accept all recommended" applies a fix. */
const RELIABLE = 0.6;

function vowels(trials: TrialInfo[]): VowelInfo[] {
  // Settings are kept by vowel, in objects that already have these names.
  const taken = trials.find((t) => t.vowel in {});
  if (taken) throw new Error(`"${taken.vowel}" cannot be the name of a vowel.`);
  const found = new Map<string, VowelInfo>();
  for (const t of trials) {
    let v = found.get(t.vowel);
    if (!v) found.set(t.vowel, (v = { vowel: t.vowel, words: [], trials: [] }));
    if (!v.words.includes(t.word)) v.words.push(t.word);
    v.trials.push(t.trial);
  }
  return [...found.values()];
}

const note = (info: SessionInfo, date: string) => `Formant analysis of ${info.name}, saved by praatrs on ${date}.
${info.simulated ? `\nThis session is simulated: ${info.simulated}\n` : ""}
trials/<n>.mat           tracks, settings and marks of each trial, as wave_viewer and audioGUI write them
wave_viewer_params.mat   settings of the vowel with most trials; each trial's file has its own
dataVals.mat             as from gen_dataVals_from_wave_viewer; bExcl = 1 marks trials that were left out
trials.csv               one row per trial, with conditions; f1_hz and f2_hz are medians over the middle half of the vowel;
                         excluded = 1: marked as bad; checked = 1: accepted by a person
decisions.json           all settings and the record of who decided what

To go on with the lab's tools, copy the .mat files and trials/ into a copy of the session's folder. The original files were not changed.
`;
