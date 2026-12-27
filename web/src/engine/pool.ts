import type { Host } from "./host";
import { SupersededError } from "./types";

export type Part = Float64Array | Float32Array;

/** One costly step of an analysis: frames that can be computed in any order and division. */
export interface Work {
  /** What the workers have to compute: the first argument of the engine's `compute`. */
  kind: string;
  /** Analyses with the same value take the same time for a frame. */
  cost: string;
  frames: number;
  /** Lower goes first. May change while the work is going on. */
  priority: { value: number };
  /** The numbers that a worker needs for a range of frames. */
  job(from: number, to: number): Promise<Float64Array>;
  /** Computes a range where the recording is, beside the pool: for drawing, which waits for nothing. */
  local?(from: number, to: number): Promise<{ value: Part; ms: number }>;
  signal: AbortSignal;
}

interface Running {
  work: Work;
  /** First frame that nobody has taken. */
  next: number;
  parts: { from: number; part: Part }[];
  done: number;
  localBusy: boolean;
  resolve: (parts: Part[]) => void;
  reject: (e: Error) => void;
}

/** A range should take about this long: short enough to give way soon, long enough to be worth sending. */
const RANGE_MS = 60;
/** Work that takes less than this is not worth dividing. */
const ALONE_MS = 40;

/** Divides work over workers. They hold no recordings, and start when there is work for them. */
export class Pool {
  #workers: { host: Host; load: number }[];
  #running: Running[] = [];
  /** Milliseconds for each frame, by `Work.cost`. */
  #cost = new Map<string, number>();

  constructor(hosts: Host[]) {
    this.#workers = hosts.map((host) => ({ host, load: 0 }));
  }

  get hosts(): Host[] {
    return this.#workers.map((w) => w.host);
  }

  get size(): number {
    return this.#workers.length;
  }

  /** The parts in order of time. */
  run(work: Work): Promise<Part[]> {
    if (work.frames === 0) return Promise.resolve([]);
    return new Promise((resolve, reject) => {
      const running: Running = { work, next: 0, parts: [], done: 0, localBusy: false, resolve, reject };
      this.#running.push(running);
      const abort = () => this.#end(running, () => reject(new SupersededError()));
      if (work.signal.aborted) abort();
      else work.signal.addEventListener("abort", abort, { once: true });
      this.#deal();
    });
  }

  #end(running: Running, tell: () => void): void {
    const at = this.#running.indexOf(running);
    if (at < 0) return;
    this.#running.splice(at, 1);
    tell();
  }

  #deal(): void {
    for (const running of this.#running) {
      if (running.work.local && !running.localBusy && this.#left(running)) {
        running.localBusy = true;
        void this.#take(running, (from, to) => running.work.local!(from, to)).then(() => {
          running.localBusy = false;
          this.#deal();
        });
      }
    }
    // Each worker has one range to compute and one waiting, whose job is prepared in the meantime.
    for (const load of [0, 1]) {
      for (const worker of this.#workers) {
        if (worker.load !== load) continue;
        const running = this.#first();
        if (!running) return;
        worker.load++;
        const { kind, priority } = running.work;
        void this.#take(running, async (from, to) => {
          const job = await running.work.job(from, to);
          return worker.host.timed<Part>("compute", [kind, job], {
            transfer: [job.buffer as ArrayBuffer],
            priority: priority.value,
          });
        }).then(() => {
          worker.load--;
          this.#deal();
        });
      }
    }
  }

  #left(running: Running): number {
    return running.work.frames - running.next;
  }

  #first(): Running | undefined {
    return this.#running
      .filter((r) => this.#left(r) && !(r.work.local && this.#milliseconds(r.work) < ALONE_MS))
      .reduce<Running | undefined>((a, b) => (a && a.work.priority.value <= b.work.priority.value ? a : b), undefined);
  }

  #milliseconds({ cost, frames }: Work): number {
    return frames * (this.#cost.get(cost) ?? Infinity);
  }

  /** Has the next range computed, and ends the work with it or on failure. */
  async #take(
    running: Running,
    compute: (from: number, to: number) => Promise<{ value: Part; ms: number }>,
  ): Promise<void> {
    const from = running.next;
    const to = from + this.#length(running);
    running.next = to;
    const { cost, frames } = running.work;
    try {
      const { value, ms } = await compute(from, to);
      const [now, before] = [ms / (to - from), this.#cost.get(cost)];
      this.#cost.set(cost, before === undefined ? now : (now + before) / 2);
      running.parts.push({ from, part: value });
      running.done += to - from;
      if (running.done === frames) {
        const parts = running.parts.sort((a, b) => a.from - b.from).map((p) => p.part);
        this.#end(running, () => running.resolve(parts));
      }
    } catch (e) {
      this.#end(running, () => running.reject(e as Error));
    }
  }

  /** Frames in the next range: smaller towards the end, so that all workers are ready at about the same time. */
  #length(running: Running): number {
    // A channel takes long, and sending it takes memory.
    if (running.work.kind === "resample") return 1;
    const left = this.#left(running);
    const takers = this.#workers.length + (running.work.local ? 1 : 0);
    const cost = this.#cost.get(running.work.cost);
    if (cost === undefined) return Math.min(left, Math.max(16, Math.ceil(running.work.frames / (8 * takers))));
    const ms = Math.min(RANGE_MS, Math.max(RANGE_MS / 6, (left * cost) / (2 * takers)));
    // Formants are computed four frames at a time.
    return Math.min(left, 4 * Math.max(1, Math.round(ms / Math.max(cost, 1e-6) / 4)));
  }
}
