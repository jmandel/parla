// One row per analysis frame, with the exact frame times.
import type { AuditoryData, Axis, FormantData, IntensityData, LtasData, MfccData, PitchData, VocalTract } from "../engine/types";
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

/** Corrected frames: 1 = chosen by a person, 2 = changed by a command for the whole contour. */
export const pitchCsv = (d: PitchData & { edited?: Uint8Array }, r: Range | null) =>
  csv([
    ["time_s", "pitch_hz", "strength", ...(d.edited ? ["corrected"] : [])],
    ...rows(d.axis, r, (i) => [d.hz[i]!, d.strength[i]!, ...(d.edited ? [d.edited[i]!] : [])]),
  ]);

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

/** A column for each band, named by its place on the scale. */
export const auditoryCsv = ({ time, bands, scale, unit, values }: AuditoryData) =>
  csv([
    ["time_s", ...Array.from({ length: bands.nx }, (_, b) => `${scale}_${Number((bands.x1 + b * bands.dx).toFixed(3))}_${unit.toLowerCase()}`)],
    ...rows(time, null, (i) => [...values.subarray(i * bands.nx, (i + 1) * bands.nx)]),
  ]);

/** c0 is the energy. */
export const mfccCsv = ({ axis, coefficients, values }: MfccData, r: Range | null) =>
  csv([
    ["time_s", ...Array.from({ length: coefficients + 1 }, (_, k) => `c${k}`)],
    ...rows(axis, r, (i) => [...values.subarray(i * (coefficients + 1), (i + 1) * (coefficients + 1))]),
  ]);

/** One row for each tube, from the glottis to the lips. */
export const tractCsv = ({ tract: { axis, area } }: VocalTract) =>
  csv([["from_m", "to_m", "relative_area"], ...Array.from(area, (v, i) => [axis.xmin + i * axis.dx, axis.xmin + (i + 1) * axis.dx, v])]);
