// The picture during a recording: the last seconds, analysed by the engine in overlapping pieces.
// It is a preview. The finished recording is analysed as a whole.
import type { DefaultSettings, SpectrogramData } from "../engine/types";
import { engine } from "../engine-instance";

/** Seconds that the picture shows. */
export const LIVE_SECONDS = 5;
/** Seconds of sound in each analysis. Longer than one step, so that frames near its edges can be left out. */
const PIECE = 0.7;
const STEP = 0.2;
/** Pitch frames this close to the end lack part of their window. */
const PITCH_EDGE = 0.08;

export interface LivePiece {
  /** Time of the start of the piece in the recording. */
  offset: number;
  /** The part that this piece adds. */
  from: number;
  to: number;
  data: SpectrogramData;
}

export class Live {
  /** The newest samples, as a ring. */
  private ring: Float32Array;
  private count = 0;
  private analysed = 0;
  private pitched = 0;
  private busy = false;
  private stopped = false;
  private peak = 0;
  pieces: LivePiece[] = [];
  pitch: { time: number; hz: number }[] = [];

  constructor(
    readonly sampleRate: number,
    private settings: DefaultSettings,
  ) {
    this.ring = new Float32Array(Math.ceil((LIVE_SECONDS + 1) * sampleRate));
  }

  get seconds(): number {
    return this.count / this.sampleRate;
  }

  add(block: Float32Array): void {
    const { ring } = this;
    const at = this.count % ring.length;
    const first = Math.min(block.length, ring.length - at);
    ring.set(block.subarray(0, first), at);
    ring.set(block.subarray(first), 0);
    this.count += block.length;
    for (const x of block) if (Math.abs(x) > this.peak) this.peak = Math.abs(x);
    if (!this.busy && this.seconds - this.analysed >= STEP) void this.analyse();
  }

  /** Largest absolute sample since the last call. */
  takePeak(): number {
    const { peak } = this;
    this.peak = 0;
    return peak;
  }

  /** Lowest and highest sample in `columns` equal parts from time `from` to `to`; NaN where there is no sound. */
  extremes(from: number, to: number, columns: number): Float32Array {
    const { ring, sampleRate, count } = this;
    const out = new Float32Array(columns * 2).fill(NaN);
    const each = ((to - from) * sampleRate) / columns;
    const oldest = Math.max(0, count - ring.length);
    for (let c = 0; c < columns; c++) {
      const a = Math.max(oldest, Math.floor(from * sampleRate + c * each));
      const b = Math.min(count, Math.floor(from * sampleRate + (c + 1) * each));
      let [lo, hi] = [Infinity, -Infinity];
      for (let i = a; i < b; i++) {
        const x = ring[i % ring.length]!;
        if (x < lo) lo = x;
        if (x > hi) hi = x;
      }
      if (lo <= hi) {
        out[c * 2] = lo;
        out[c * 2 + 1] = hi;
      }
    }
    return out;
  }

  private latest(seconds: number): { samples: Float32Array; offset: number } {
    const n = Math.min(Math.round(seconds * this.sampleRate), this.count);
    const first = this.count - n;
    return { samples: Float32Array.from({ length: n }, (_, i) => this.ring[(first + i) % this.ring.length]!), offset: first / this.sampleRate };
  }

  private async analyse(): Promise<void> {
    this.busy = true;
    try {
      const end = this.seconds;
      // After a delay, catch up as far as the picture reaches.
      const { samples, offset } = this.latest(Math.min(PIECE + Math.max(0, end - this.analysed - STEP), LIVE_SECONDS));
      const info = await engine.openSamples([samples], this.sampleRate);
      try {
        const settings = { ...this.settings.spectrogram, timeStep: 0.004 };
        const [data, pitch] = await Promise.all([
          engine.spectrogram(info.id, settings, 0, info.duration, "live"),
          engine.pitch(info.id, this.settings.pitch.filteredAc, "live"),
        ]);
        if (this.stopped) return;
        this.pieces.push({ offset, from: Math.max(this.analysed, offset), to: end, data });
        pitch.hz.forEach((hz, i) => {
          const time = offset + pitch.axis.x1 + i * pitch.axis.dx;
          if (time > this.pitched && time <= end - PITCH_EDGE) {
            this.pitch.push({ time, hz });
            this.pitched = time;
          }
        });
        this.analysed = end;
        const start = end - LIVE_SECONDS - 1;
        this.pieces = this.pieces.filter((p) => p.to > start);
        this.pitch = this.pitch.filter((p) => p.time > start);
      } finally {
        void engine.close(info.id).catch(() => {});
      }
    } catch {
      // The first pieces can be too short to analyse. The recording itself does not depend on this.
    } finally {
      this.busy = false;
    }
  }

  stop(): void {
    this.stopped = true;
  }
}
