import { readAmr } from "../audio/amr";
import { readByBrowser } from "../audio/browser-decoder";
import { TextAligner } from "./align";
import { MfaAligner } from "./mfa";
import { Transcriber } from "./transcribe";
import { slow } from "./edits";
import { type Edited, Host, type Recipe, type Trace } from "./host";
import { type Part, Pool } from "./pool";
import type { Method } from "./protocol";
import {
  type Axis,
  type EditedRecording,
  type EditStep,
  type Engine,
  type MeasuredQuantity,
  type Measurements,
  type MoreMeasurements,
  type MoreQuantity,
  type RecordingInfo,
  SupersededError,
} from "./types";

/** Starts workers when they are first needed. One engine serves the whole app. */
export function createEngine(): Engine {
  return new Client();
}

/**
 * Analyses of a whole recording (or, for CPPS, of a range), in the order in which they are done. It holds
 * for every single step and range of frames, so that a long analysis never holds back a short one.
 */
const PRIORITY = {
  spectrogram: 1,
  intensity: 2,
  pitch: 3,
  manipulation: 3,
  formants: 4,
  ceilings: 4,
  lpc: 4,
  harmonicity: 5,
  voice: 6,
  cpps: 7,
  gne: 7,
};
/**
 * Resampling for formants is handed to the pool before the analysis worker filters the recording for pitch,
 * so that both are done at the same time.
 */
const PREPARE = 2.5;
/** Samples of all channels; 6 minutes at 44.1 kHz. */
const LARGE = 2 ** 24;
type Analysis = Exclude<keyof typeof PRIORITY, "spectrogram">;

/** An analysis in progress. Several calls may wait for it; it stops when none does any more. */
interface Shared {
  id: number;
  done: Promise<void>;
  users: number;
  controller: AbortController;
  priority: { value: number };
}

/** Exported for the tests, which stop it and make it crash. */
export class Client implements Engine {
  #nextId = 1;
  #nextTask = 1;
  /** Open recordings. */
  #recipes = new Map<number, Recipe>();
  /** Those that are resampled one after the other in the analysis worker, to save memory. */
  #large = new Set<number>();
  /** Samples of all channels. */
  #samples = new Map<number, number>();
  // A worker does one thing at a time, so what must not wait for each other is in different workers.
  /** Opening, drawing and playing: every call is short. */
  #drawing: Host;
  /** Prepares and finishes the analyses, remembers their results, and does everything that uses them. */
  #analysis: Host;
  /** The costly step of the analyses. */
  #pool: Pool;

  /** The size of the pool is by default the number of cores, less one for the page itself. */
  constructor(
    poolSize = Math.min(8, Math.max(1, (navigator.hardwareConcurrency || 2) - 1)),
    trace?: (t: Trace) => void,
  ) {
    this.#drawing = new Host(this.#recipes, "drawing", trace, this.#replaced);
    this.#analysis = new Host(this.#recipes, "analysis", trace, this.#replaced);
    this.#pool = new Pool(Array.from({ length: poolSize }, (_, i) => new Host(new Map(), `pool ${i + 1}`, trace)));
  }

  // ---- Only the newest call matters ----

  #newest = new Map<string, AbortController>();

  /** Drops an older call with this key. `run` should stop when its signal says so. */
  async #replacing<T>(key: string, run: (signal: AbortSignal) => Promise<T>): Promise<T> {
    const older = this.#newest.get(key);
    const controller = new AbortController();
    this.#newest.set(key, controller);
    // First, so that an analysis that both need goes on.
    const result = run(controller.signal);
    older?.abort();
    try {
      const value = await Promise.race([result, aborted(controller.signal)]);
      return value;
    } finally {
      if (this.#newest.get(key) === controller) this.#newest.delete(key);
    }
  }

  /** The same for making a recording. */
  #making(key: string, make: (signal: AbortSignal) => Promise<RecordingInfo>): Promise<RecordingInfo> {
    return this.#replacing(key, async (signal) => {
      const info = await make(signal);
      // Nobody will know the number, and so close it.
      if (signal.aborted) void this.close(info.id);
      return info;
    });
  }

  /** A short call to a worker. */
  #short<T>(host: Host, method: Method, id: number, args: unknown[], view = "main"): Promise<T> {
    return host.call(method, [id, ...args], { id, key: `${method} ${id} ${view}` });
  }

  // ---- Analyses ----

  #shared = new Map<string, Shared>();

  /** Makes sure that the analysis worker has this result. */
  #analyse(kind: Analysis, id: number, settings: unknown, signal: AbortSignal, from = 0, to = 0): Promise<void> {
    const key = JSON.stringify([kind, id, settings, from, to]);
    let shared = this.#shared.get(key);
    if (!shared) {
      const controller = new AbortController();
      const priority = { value: PRIORITY[kind] };
      const done = this.#carryOut(kind, id, settings, from, to, controller.signal, priority).finally(() => {
        if (this.#shared.get(key)?.controller === controller) this.#shared.delete(key);
      });
      done.catch(() => {});
      shared = { id, done, users: 0, controller, priority };
      this.#shared.set(key, shared);
    }
    const { done, controller } = shared;
    const user = shared;
    user.users++;
    signal.addEventListener("abort", () => {
      if (--user.users > 0) return;
      controller.abort();
      if (this.#shared.get(key) === user) this.#shared.delete(key);
    });
    return Promise.race([done, aborted(signal)]);
  }

  /** Whether the pool can resample while the analysis worker does other things. */
  #resampleElsewhere(id: number): boolean {
    return this.#pool.size > 2 && !this.#large.has(id);
  }

  /** One promise for every analysis that the analysis worker has prepared and not finished. */
  #prepared = new Set<Promise<void>>();

  async #carryOut(
    kind: Analysis,
    id: number,
    settings: unknown,
    from: number,
    to: number,
    signal: AbortSignal,
    priority: { value: number },
  ): Promise<void> {
    const task = this.#nextTask++;
    const elsewhere = this.#resampleElsewhere(id);
    const stopped = () => {
      if (signal.aborted) throw new SupersededError();
    };
    /** What the pool has to do; null when the result is known. */
    type Stage = { frames: number; kind: string } | null;
    const start = () =>
      this.#analysis.call<Stage>("start", [task, id, kind, settings, from, to, elsewhere], {
        id,
        priority: elsewhere && kind === "formants" ? PREPARE : priority.value,
      });
    let stage = await start().catch(async (e: Error) => {
      // Prepared recordings take much memory until their analysis is finished. With an hour of sound there
      // is room for one at a time.
      if (!e.message.includes("memory") || this.#prepared.size === 0) throw e;
      await Promise.allSettled(this.#prepared);
      stopped();
      return start();
    });
    let release = () => {};
    const holds = new Promise<void>((resolve) => (release = resolve));
    this.#prepared.add(holds);
    try {
      // Usually once; an analysis may have more stages.
      while (stage) {
        stopped();
        const urgent = stage.kind === "resample" && kind === "formants";
        const parts = await this.#pool.run({
          ...stage,
          cost: `${stage.kind} ${kind} ${JSON.stringify(settings)}`,
          priority: urgent ? { value: PREPARE } : priority,
          job: (a, b) => this.#analysis.call("job", [task, a, b], { id, priority: urgent ? PREPARE : priority.value }),
          signal,
        });
        stage = await this.#analysis.call<Stage>("finish", [task, parts], {
          id,
          priority: priority.value,
          transfer: parts.map((p) => p.buffer as ArrayBuffer),
        });
      }
    } catch (e) {
      // Before anything that waits for the memory.
      await this.#analysis.call("forget", [task], { priority: 0 }).catch(() => {});
      throw e;
    } finally {
      this.#prepared.delete(holds);
      release();
    }
  }

  /** A result of an analysis for drawing, or something else made of it by `method`. */
  #layer<T>(
    kind: "pitch" | "formants" | "intensity",
    id: number,
    settings: unknown,
    view = "main",
    method: Method = kind,
  ): Promise<T> {
    return this.#replacing(`${method} ${id} ${view}`, async (signal) => {
      await this.#analyse(kind, id, settings, signal);
      return this.#analysis.call<T>(method, [id, settings], { id });
    });
  }

  measure: Engine["measure"] = (id, settings, from, to, view = "main", early) =>
    this.#replacing(`measure ${id} ${view}`, async (signal) => {
      const problems: Measurements["problems"] = {};
      const attempt = (quantity: MeasuredQuantity, analysis: Promise<void>) =>
        analysis.catch((e: Error) => {
          if (e instanceof SupersededError) throw e;
          problems[quantity] = e.message;
        });
      const quick = [
        attempt("pitch", this.#analyse("pitch", id, settings.pitch, signal)),
        attempt("formants", this.#analyse("formants", id, settings.formant, signal)),
        attempt("intensity", this.#analyse("intensity", id, settings.intensity, signal)),
      ];
      // These are for the whole recording, so that the next measurement can use them as well.
      const slow: Partial<Record<MeasuredQuantity, Promise<void>>> = {
        harmonicity: attempt("harmonicity", this.#analyse("harmonicity", id, settings.harmonicity, signal)),
      };
      if (from !== to) slow.voice = attempt("voice", this.#analyse("voice", id, settings.voice, signal));
      for (const promise of Object.values(slow)) promise.catch(() => {});

      const known = async (): Promise<Measurements> => {
        const m = await this.#analysis.call<Measurements>("measureQuickly", [id, settings, from, to], { id });
        const pending = m.pending.filter((q) => problems[q] === undefined);
        return { ...m, problems: { ...m.problems, ...problems }, pending };
      };
      await Promise.all(quick);
      const first = await known();
      if (first.pending.length === 0) return first;
      if (!signal.aborted) early?.(first);
      const late = first.pending.map((q) => {
        if (q !== "cpps") return slow[q]!;
        // Of the range itself, clipped to the recording. If it has to be resampled in the analysis worker,
        // then after the others, which have to be finished there.
        const cpps = () => this.#analyse("cpps", id, settings.cpps, signal, first.from, first.to);
        const before = this.#resampleElsewhere(id) ? [] : Object.values(slow);
        return attempt("cpps", Promise.all(before).then(cpps));
      });
      let missing = late.length;
      const tell = async () => {
        if (--missing === 0 || !early) return;
        const m = await known();
        if (m.pending.length && !signal.aborted) early(m);
      };
      await Promise.all(late.map((analysis) => analysis.then(tell)));
      return { ...(await known()), pending: [] };
    });

  // ---- Drawing and playing ----

  peaks: Engine["peaks"] = (id, channel, from, to, columns, view) =>
    this.#short(this.#drawing, "peaks", id, [channel, from, to, columns], view);

  samples: Engine["samples"] = (id, from, to) => this.#drawing.call("samples", [id, from, to], { id });

  spectrogram: Engine["spectrogram"] = (id, settings, from, to, view = "main") =>
    this.#replacing(`spectrogram ${id} ${view}`, async (signal) => {
      const { time, frequency, first } = await this.#drawing.call<{ time: Axis; frequency: Axis; first: number }>(
        "spectrogramPlan",
        [id, settings, from, to],
        { id },
      );
      const parts = await this.#pool.run({
        kind: "spectrogram",
        cost: `spectrogram ${JSON.stringify(settings)}`,
        frames: time.nx,
        priority: { value: PRIORITY.spectrogram },
        job: (a, b) => this.#drawing.call("spectrogramJob", [id, settings, first + a, first + b], { id }),
        local: (a, b) => this.#drawing.timed("spectrogramPart", [id, settings, first + a, first + b], { id }),
        signal,
      });
      return { time, frequency, db: joined(parts) };
    });

  encodeWav: Engine["encodeWav"] = (id, from, to) => this.#drawing.call("encodeWav", [id, from, to], { id });

  #aligner = new TextAligner((id, from, to) => this.#drawing.call("alignJob", [id, from, to], { id }));
  align: Engine["align"] = (...args) => this.#aligner.align(...args);

  #transcriber = new Transcriber((id, from, to) => this.#drawing.call("transcribeJob", [id, from, to], { id }));
  transcribe: Engine["transcribe"] = (...args) => this.#transcriber.transcribe(...args);
  prepareWords: Engine["prepareWords"] = async (heard, aligned) => {
    await Promise.all([this.#transcriber.prepare(heard), aligned === null ? null : this.#aligner.prepare(aligned)]);
  };

  #mfaAligner = new MfaAligner((id, from, to) => this.#drawing.call("transcribeJob", [id, from, to], { id }));
  alignMfa: Engine["alignMfa"] = (...args) => this.#mfaAligner.align(...args);
  prepareMfa: Engine["prepareMfa"] = () => this.#mfaAligner.prepare();

  parseTextGrid: Engine["parseTextGrid"] = (bytes) =>
    this.#drawing.call("parseTextGrid", [bytes], { transfer: [bytes] });

  writeTextGrid: Engine["writeTextGrid"] = (grid) => this.#drawing.call("writeTextGrid", [grid]);

  // ---- Recordings ----

  /** Adds a recording that the call makes. */
  async #add<T extends RecordingInfo>(recipe: Recipe, info: Promise<T>): Promise<T> {
    const result = await info;
    this.#recipes.set(recipe.id, recipe);
    this.#samples.set(recipe.id, result.duration * result.sampleRate * result.channels);
    if (result.duration * result.sampleRate * result.channels > LARGE) this.#large.add(recipe.id);
    return result;
  }

  /** Has a worker make a new recording, and keeps it for the others. */
  async #made(host: Host, method: Method, args: unknown[], options: { id?: number }): Promise<RecordingInfo> {
    const id = this.#nextId++;
    type Made = { info: RecordingInfo; axis: Axis; samples: Float64Array<ArrayBuffer> };
    const { info, axis, samples } = await host.call<Made>(method, [id, ...args], options);
    return this.#add({ id, axis, samples: new Blob([samples]) }, Promise.resolve(info));
  }

  open: Engine["open"] = async (bytes) => {
    const id = this.#nextId++;
    const start = new TextDecoder("latin1").decode(bytes.slice(0, 4));
    const compressed = !["RIFF", "RF64", "FORM", ""].includes(start);
    const whole = new Blob([bytes]);
    const recipe = { id, bytes: whole, compressed };
    // Analyses are asked for as soon as a recording is open.
    void this.#analysis.preload(recipe);
    try {
      return await this.#add(recipe, this.#drawing.call("open", [id, bytes], { transfer: [bytes], compressed }));
    } catch (e) {
      // Phones record in formats that the engine does not know, such as Opus. The browser often does.
      const read = compressed ? ((await readAmr(await whole.arrayBuffer())) ?? (await readByBrowser(await whole.arrayBuffer()))) : null;
      if (!read) throw e;
      return this.openSamples(read.channels, read.sampleRate);
    }
  };

  openSamples: Engine["openSamples"] = (channels, sampleRate) => {
    const id = this.#nextId++;
    const recipe = { id, channels: channels.map((c) => new Blob([c as Float32Array<ArrayBuffer>])), sampleRate };
    return this.#add(recipe, this.#drawing.call("openSamples", [id, channels, sampleRate]));
  };

  close: Engine["close"] = async (id) => {
    this.#recipes.delete(id);
    this.#large.delete(id);
    this.#samples.delete(id);
    for (const [opened, result] of this.#results) if (result.id === id) this.#results.delete(opened);
    await Promise.all([this.#drawing.close(id), this.#analysis.close(id)]);
  };

  // ---- What uses the analyses ----

  pitch: Engine["pitch"] = (id, settings, view) => this.#layer("pitch", id, settings, view);

  editedPitch: Engine["editedPitch"] = (id, settings, edits, view = "main") =>
    this.#replacing(`editedPitch ${id} ${view}`, async (signal) => {
      await this.#analyse("pitch", id, settings, signal);
      return this.#analysis.call("editedPitch", [id, settings, edits], { id });
    });

  pitchCandidates: Engine["pitchCandidates"] = (id, settings, edits, from, to, view = "main") =>
    this.#replacing(`pitchCandidates ${id} ${view}`, async (signal) => {
      await this.#analyse("pitch", id, settings, signal);
      return this.#analysis.call("pitchCandidates", [id, settings, edits, from, to], { id });
    });

  /** After an analysis, before anything that waits: a person has clicked. Every one of these calls counts. */
  async #edit<T>(kind: "pitch" | "voice", method: Method, id: number, settings: unknown, ...args: unknown[]): Promise<T> {
    await this.#analyse(kind, id, settings, new AbortController().signal);
    return this.#analysis.call<T>(method, [id, settings, ...args], { id, priority: -1 });
  }

  changePitch: Engine["changePitch"] = (id, settings, edits, change) =>
    this.#edit("pitch", "changePitch", id, settings, edits, change);

  fitPitchEdits: Engine["fitPitchEdits"] = (id, settings, edits) =>
    this.#edit("pitch", "fitPitchEdits", id, settings, edits);

  writePitch: Engine["writePitch"] = (id, settings, edits) => this.#edit("pitch", "writePitch", id, settings, edits);

  pulses: Engine["pulses"] = (id, settings, edits, from, to, view = "main") =>
    this.#replacing(`pulses ${id} ${view}`, async (signal) => {
      await this.#analyse("voice", id, settings, signal);
      return this.#analysis.call("pulses", [id, settings, edits, from, to], { id });
    });

  changePulses: Engine["changePulses"] = (id, settings, edits, change) =>
    this.#edit("voice", "changePulses", id, settings, edits, change);

  fitPulseEdits: Engine["fitPulseEdits"] = (id, settings, edits) =>
    this.#edit("voice", "fitPulseEdits", id, settings, edits);

  formants: Engine["formants"] = (id, settings, view) => this.#layer("formants", id, settings, view);

  intensity: Engine["intensity"] = (id, settings, view) => this.#layer("intensity", id, settings, view);

  /** Of a long range this takes a while, hence not with the drawing. */
  spectrum: Engine["spectrum"] = (id, from, to, view) => this.#short(this.#analysis, "spectrum", id, [from, to], view);

  ltas: Engine["ltas"] = (id, bandwidth, from, to, view) =>
    this.#short(this.#analysis, "ltas", id, [bandwidth, from, to], view);

  resynthesise: Engine["resynthesise"] = (id, settings, pitch, duration, view = "main", edits = null) =>
    this.#making(`resynthesise ${id} ${view}`, async (signal) => {
      await this.#analyse(edits ? "pitch" : "manipulation", id, settings, signal);
      return this.#made(this.#analysis, "resynthesise", [id, settings, pitch, duration, edits], { id });
    });

  pitchPoints: Engine["pitchPoints"] = (id, settings, stylise, view = "main", edits = null) =>
    this.#replacing(`pitchPoints ${id} ${view}`, async (signal) => {
      await this.#analyse(edits ? "pitch" : "manipulation", id, settings, signal);
      return this.#analysis.call("pitchPoints", [id, settings, stylise, edits], { id });
    });

  simplifyPoints: Engine["simplifyPoints"] = (points, semitones) =>
    this.#analysis.call("simplifyPoints", [points, semitones]);

  vowels: Engine["vowels"] = (id, settings, intervals, part, view = "main") =>
    this.#replacing(`vowels ${id} ${view}`, async (signal) => {
      await this.#analyse("formants", id, settings, signal);
      const times = Float64Array.from(intervals.flatMap(({ start, end }) => [start, end]));
      return this.#analysis.call("vowels", [id, settings, times, part], { id });
    });

  formantGrid: Engine["formantGrid"] = (id, settings, view) => this.#layer("formants", id, settings, view, "formantGrid");

  voiceSource: Engine["voiceSource"] = (id, settings, view = "main") =>
    this.#making(`voiceSource ${id} ${view}`, async (signal) => {
      await this.#analyse("lpc", id, settings, signal);
      return this.#made(this.#analysis, "voiceSource", [id, settings], { id });
    });

  shiftFormant: Engine["shiftFormant"] = (grid, formant, shift, from, to) =>
    this.#drawing.call("shiftFormant", [grid, formant, shift, from, to]);

  changeFormants: Engine["changeFormants"] = (id, before, after, view = "main") =>
    this.#making(`changeFormants ${id} ${view}`, () =>
      this.#made(this.#analysis, "changeFormants", [id, before, after], { id }),
    );

  movedFormants: Engine["movedFormants"] = (id, changed, after, settings, from, to, view = "main") =>
    this.#replacing(`movedFormants ${id} ${view}`, async (signal) => {
      await Promise.all([id, changed].map((i) => this.#analyse("formants", i, settings, signal)));
      return this.#analysis.call("movedFormants", [id, changed, after, settings, from, to], { id });
    });

  /** Before anything that waits, because a person has clicked and wants to hear it. */
  vowelSound: Engine["vowelSound"] = (settings, path, duration) =>
    this.#drawing.call("vowelSound", [settings, path, duration], { priority: -1 });

  vowelRecording: Engine["vowelRecording"] = (settings, path, duration) =>
    this.#made(this.#drawing, "vowelRecording", [settings, path, duration], {});

  changeVowelPath: Engine["changeVowelPath"] = (path, change) => this.#drawing.call("changeVowelPath", [path, change]);

  summariseVowels: Engine["summariseVowels"] = (marks, scale, size) =>
    this.#drawing.call("summariseVowels", [marks, scale, size]);

  toScale: Engine["toScale"] = (hertz, scale) => this.#drawing.call("toScale", [hertz, scale]);

  fromScale: Engine["fromScale"] = (values, scale) => this.#drawing.call("fromScale", [values, scale]);

  ceilings: Engine["ceilings"] = (id, settings, from, to, view = "main") =>
    this.#replacing(`ceilings ${id} ${view}`, async (signal) => {
      await this.#analyse(settings.automaticCeiling?.finder ? "formants" : "ceilings", id, settings, signal);
      return this.#analysis.call("ceilings", [id, settings, from, to], { id });
    });

  vocalTract: Engine["vocalTract"] = (id, settings, time, view = "main") =>
    this.#replacing(`vocalTract ${id} ${view}`, async (signal) => {
      await this.#analyse("lpc", id, settings, signal);
      return this.#analysis.call("vocalTract", [id, settings, time], { id });
    });

  // ---- Pauses and more measurements ----

  silences: Engine["silences"] = (id, settings, view) => this.#short(this.#analysis, "silences", id, [settings], view);

  speechActivity: Engine["speechActivity"] = (id, settings, view) =>
    this.#short(this.#analysis, "speechActivity", id, [settings], view);

  measureMore: Engine["measureMore"] = (id, settings, from, to, what, view = "main") =>
    this.#replacing(`measureMore ${id} ${view}`, async (signal) => {
      const measure = (what: MoreQuantity[]) =>
        this.#analysis.call<MoreMeasurements>("measureMore", [id, settings, from, to, what], { id });
      if (!what.includes("gne") || from === to) return measure(what);
      // The range clipped to the recording, for which the analysis worker then knows it.
      const range = await measure([]);
      try {
        await this.#analyse("gne", id, settings.gne, signal, range.from, range.to);
      } catch (e) {
        if (e instanceof SupersededError) throw e;
        const others = await measure(what.filter((q) => q !== "gne"));
        return { ...others, problems: { ...others.problems, gne: (e as Error).message } };
      }
      return measure(what);
    });

  nearestPeak: Engine["nearestPeak"] = (id, from, to, frequency, view) =>
    this.#short(this.#analysis, "nearestPeak", id, [from, to, frequency], view);

  voicedLtas: Engine["voicedLtas"] = (id, settings, from, to, view) =>
    this.#short(this.#analysis, "voicedLtas", id, [settings, from, to], view);

  harmonicLtas: Engine["harmonicLtas"] = (id, settings, from, to, view) =>
    this.#short(this.#analysis, "harmonicLtas", id, [settings, from, to], view);

  trendLine: Engine["trendLine"] = (id, trend, settings, from, to, view) =>
    this.#short(this.#analysis, "trendLine", id, [trend, settings, from, to], view);

  auditorySpectrogram: Engine["auditorySpectrogram"] = (id, settings, from, to, view) =>
    this.#short(this.#analysis, "auditorySpectrogram", id, [settings, from, to], view);

  mfcc: Engine["mfcc"] = (id, settings, view) => this.#short(this.#analysis, "mfcc", id, [settings], view);

  // ---- Editing the sound ----

  /** The results of `edit` by the opened recording. Their numbers are replaced by the next one's. */
  #results = new Map<number, { id: number; steps: string[]; since: number }>();
  #replaced = new Set<number>();

  /**
   * Both workers have the sound, and each does short steps itself, first the one for drawing. A step that takes long is done
   * by the other one, so that drawing goes on, and handed over.
   */
  edit: Engine["edit"] = (opened, steps, sources = {}) =>
    this.#replacing(`edit ${opened}`, async (signal) => {
      const base = this.#recipes.get(opened);
      if (!base) throw new Error("This recording is not open.");
      const files = new Map<number, Recipe>();
      for (const source of Object.values(sources)) {
        const file = source.recording === undefined ? undefined : this.#recipes.get(source.recording);
        if (file) files.set(file.id, file);
      }
      const id = this.#nextId++;
      const edited: Edited = { opened: base, large: this.#large.has(opened), steps, sources, files };
      const recipe: Recipe = { id, edited };

      const earlier = this.#results.get(opened);
      const all = steps.map((step) => JSON.stringify([step, "source" in step ? sources[step.source] : null]));
      const differs = all.findIndex((step, i) => step !== earlier?.steps[i]);
      const common = differs < 0 ? all.length : differs;
      // From results that were handed over, the worker for drawing knows no way back.
      let since = earlier?.since ?? 0;
      const samples = this.#samples.get(opened) ?? 0;
      const long = common < since || steps.slice(common).some((step: EditStep) => slow(step, samples));
      const host = long ? this.#analysis : this.#drawing;
      const info = await host.call<EditedRecording>("editedInfo", [id], { recipe, priority: -1 });
      if (long) {
        type Exact = { axis: Axis; samples: Float64Array<ArrayBuffer> };
        const { axis, samples } = await host.call<Exact>("exactSamples", [id], { recipe, priority: -1 });
        edited.exact = { axis, samples: new Blob([samples]), changes: info.changes };
        since = steps.length;
      }
      if (signal.aborted) throw new SupersededError();
      if (earlier) this.#replace(earlier.id);
      this.#results.set(opened, { id, steps: all, since });
      void (long ? this.#drawing : this.#analysis).preload(recipe);
      return this.#add(recipe, Promise.resolve(info));
    });

  /** Drops an earlier result and all that is being done with it. */
  #replace(id: number): void {
    this.#recipes.delete(id);
    this.#large.delete(id);
    this.#samples.delete(id);
    this.#replaced.add(id);
    for (const [key, shared] of this.#shared) {
      if (shared.id !== id) continue;
      this.#shared.delete(key);
      shared.controller.abort();
    }
  }

  nearestZeroCrossings: Engine["nearestZeroCrossings"] = (id, channel, times) =>
    this.#drawing.call("nearestZeroCrossings", [id, channel, Float64Array.from(times)], { id });

  oneChannel: Engine["oneChannel"] = async (id, channel) => {
    const of = this.#recipes.get(id);
    if (!of) throw this.#replaced.has(id) ? new SupersededError() : new Error("This recording is not open.");
    const recipe: Recipe = { id: this.#nextId++, of, channel };
    void this.#analysis.preload(recipe);
    return this.#add(recipe, this.#drawing.call("editedInfo", [recipe.id], { recipe }));
  };

  followEdit: Engine["followEdit"] = (grid, changes, inserted = null) =>
    this.#drawing.call("followEdit", [grid, changes, inserted]);

  followTimes: Engine["followTimes"] = (times, changes) => this.#drawing.call("followTimes", [times, changes]);

  textGridPart: Engine["textGridPart"] = (grid, from, to) => this.#drawing.call("textGridPart", [grid, from, to]);

  defaults: Engine["defaults"] = () => this.#drawing.call("defaults", []);

  // ---- For tests ----

  /** Stops the workers. They start again if the engine is used again. */
  terminate(): void {
    this.#aligner.stop();
    this.#mfaAligner.stop();
    this.#transcriber.stop();
    for (const host of [this.#drawing, this.#analysis, ...this.#pool.hosts]) host.stop();
  }

  /** Bytes of memory of the engines in the workers. */
  async memory(): Promise<{ drawing: number; analysis: number; pool: number }> {
    const of = async (host: Host) => (host.started ? host.call<number>("memory", []) : 0);
    const pool = await Promise.all(this.#pool.hosts.map(of));
    return {
      drawing: await of(this.#drawing),
      analysis: await of(this.#analysis),
      pool: pool.reduce((a, b) => a + b, 0),
    };
  }

  /** Makes workers crash, as a bug would. */
  panic(): Promise<unknown>[] {
    return [this.#drawing, this.#analysis, this.#pool.hosts[0]!].map((host) => host.call("panic", []));
  }
}

/** Rejects when the signal is given. */
function aborted(signal: AbortSignal): Promise<never> {
  const promise = new Promise<never>((_, reject) => {
    if (signal.aborted) reject(new SupersededError());
    signal.addEventListener("abort", () => reject(new SupersededError()), { once: true });
  });
  promise.catch(() => {});
  return promise;
}

function joined(parts: Part[]): Float32Array {
  if (parts.length === 1) return parts[0] as Float32Array;
  const all = new Float32Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const part of parts) {
    all.set(part, at);
    at += part.length;
  }
  return all;
}
