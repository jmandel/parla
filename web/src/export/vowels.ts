// The vowels of the plane as tables.
import type { FrequencyScale, VowelGroup } from "../engine/types";
import type { Token } from "../vowels/state";
import { csv } from "./columns";

export const tokensCsv = (tokens: Token[]): string =>
  csv([
    ["file", "label", "vowel", "start_s", "end_s", "duration_s", "f1_hz", "f2_hz", "f3_hz", "f4_hz"],
    ...tokens.map((t) => [t.from.name, t.text, t.label, t.start, t.end, t.end - t.start, ...t.formants]),
  ]);

/** Means are made on the scale of the plane and turned back into Hz; the deviations stay on it. */
export const meansCsv = (groups: VowelGroup[], scale: FrequencyScale): string =>
  csv([
    ["vowel", "count", "f1_hz", "f2_hz", `f1_sd_${scale}`, `f2_sd_${scale}`],
    ...groups.map((g) => [g.label, g.count, g.f1, g.f2, g.covariance && Math.sqrt(g.covariance.yy), g.covariance && Math.sqrt(g.covariance.xx)]),
  ]);
