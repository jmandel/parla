import type { EditStep } from "./types";

/** Samples that the slower steps get through in some 100 ms. */
const FILTER = 2 ** 21;
const ANALYSIS = 2 ** 18;

/** Whether a step may take so long that drawing should not wait for it; `samples` is the size of the whole sound. */
export function slow(step: EditStep, samples: number): boolean {
  switch (step.kind) {
    // These read the whole sound, whatever they change.
    case "reduceNoise":
    case "lengthen":
    case "manipulation":
    case "formants":
      return samples > ANALYSIS;
    case "filter":
    case "resample":
      return samples > FILTER;
    // The other sound may be long, and may have to be resampled.
    case "append":
    case "addChannels":
      return true;
    default:
      return false;
  }
}
