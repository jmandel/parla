// How far two analyses of the same recording are apart.
import type { FormantData } from "./engine/types";

/** Beyond this share of its frequency, a formant counts as another one. */
export const FAR = 0.2;

/** The share of the frames of `a` in the range in which F1, and F2, is far from that of `b`; null if there are none with both. */
export function shareFar(a: FormantData, b: FormantData, from: number, to: number): [number, number] | null {
  const far = [0, 0];
  let frames = 0;
  for (let i = Math.max(0, Math.ceil((from - a.axis.x1) / a.axis.dx)); i < a.axis.nx; i++) {
    const t = a.axis.x1 + i * a.axis.dx;
    if (t > to) break;
    const k = Math.round((t - b.axis.x1) / b.axis.dx);
    if (k < 0 || k >= b.axis.nx) continue;
    const ratios = far.map((_, n) => a.hz[i * a.perFrame + n]! / b.hz[k * b.perFrame + n]!);
    if (ratios.some((r) => !Number.isFinite(r))) continue;
    frames++;
    ratios.forEach((r, n) => (far[n]! += Number(Math.abs(r - 1) > FAR)));
  }
  return frames ? [far[0]! / frames, far[1]! / frames] : null;
}
