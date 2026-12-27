// One row per analysis frame, with the exact frame times.
import type { Axis, FormantData, IntensityData, LtasData, PitchData, VocalTract } from "../engine/types";
import type { Range } from "../view/timeline";
import { csv } from "./columns";

function rows(axis: Axis, range: Range | null, row: (i: number) => (number | null)[]): (number | null)[][] {
  const out = [];
  for (let i = 0; i < axis.nx; i++) {
    const t = axis.x1 + i * axis.dx;
    if (!range || (t >= range.from && t <= range.to)) out.push([t, ...row(i)]);
  }
  return out;
}

export const pitchCsv = (d: PitchData, r: Range | null) =>
  csv([["time_s", "pitch_hz", "strength"], ...rows(d.axis, r, (i) => [d.hz[i]!, d.strength[i]!])]);

/** Spectra: one row for each component or band. */
export const spectrumCsv = ({ axis, db }: LtasData) =>
  csv([["frequency_hz", "level_db_per_hz"], ...Array.from(db, (v, i) => [axis.x1 + i * axis.dx, v])]);

export const intensityCsv = (d: IntensityData, r: Range | null) =>
  csv([["time_s", "intensity_db"], ...rows(d.axis, r, (i) => [d.db[i]!])]);

export function formantCsv(d: FormantData, r: Range | null): string {
  const slots = Array.from({ length: d.perFrame }, (_, n) => n);
  return csv([
    ["time_s", ...slots.flatMap((n) => [`f${n + 1}_hz`, `b${n + 1}_hz`]), ...(d.ceiling ? ["ceiling_hz"] : [])],
    ...rows(d.axis, r, (i) => [...slots.flatMap((n) => [d.hz[i * d.perFrame + n]!, d.bandwidth[i * d.perFrame + n]!]), ...(d.ceiling ? [d.ceiling[i]!] : [])]),
  ]);
}

/** One row for each tube, from the glottis to the lips. */
export const tractCsv = ({ tract: { axis, area } }: VocalTract) =>
  csv([["from_m", "to_m", "relative_area"], ...Array.from(area, (v, i) => [axis.xmin + i * axis.dx, axis.xmin + (i + 1) * axis.dx, v])]);
