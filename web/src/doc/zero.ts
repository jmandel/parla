// Zero crossings as in Praat: between two samples of different sign, on the straight line through them, in the first channel.

/** The samples from number `first` on; sample i of the recording is at (i + 0.5) / rate. */
export interface Stretch {
  samples: ArrayLike<number>;
  first: number;
  rate: number;
}

const above = (v: number) => v >= 0;

function crossing({ samples, first, rate }: Stretch, i: number): number {
  const [a, b] = [samples[i]!, samples[i + 1]!];
  return (first + i + 0.5 + a / (a - b)) / rate;
}

/** The nearest one, and whether a nearer one could lie outside the stretch. Null if there is none in it. */
export function nearestCrossing(s: Stretch, time: number): { time: number | null; sure: boolean } {
  const { samples, first, rate } = s;
  const n = samples.length;
  const left = Math.floor(time * rate - 0.5) - first;
  const crosses = (i: number) => i >= 0 && i + 1 < n && above(samples[i]!) !== above(samples[i + 1]!);
  if (crosses(left)) return { time: crossing(s, left), sure: true };
  let [i, k] = [Math.min(left - 1, n - 2), Math.max(left + 1, 0)];
  while (i >= 0 && !crosses(i)) i--;
  while (k + 1 < n && !crosses(k)) k++;
  const before = i >= 0 ? crossing(s, i) : null;
  const after = k + 1 < n ? crossing(s, k) : null;
  const best = before === null ? after : after === null ? before : time - before < after - time ? before : after;
  const reach = best === null ? Infinity : Math.abs(best - time);
  return { time: best, sure: time - (first + 0.5) / rate >= reach && (first + n - 0.5) / rate - time >= reach };
}
