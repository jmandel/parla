// How values are written. An undefined value is "–", never 0.

import type { PitchUnit } from "./engine/types";

export const NONE = "–";

type Value = number | null | undefined;
const defined = (v: Value): v is number => v !== null && v !== undefined && Number.isFinite(v);

export const fixed = (v: Value, digits: number): string => {
  if (!defined(v)) return NONE;
  const s = v.toFixed(digits);
  return s.startsWith("-") ? (Number(s) === 0 ? s.slice(1) : `−${s.slice(1)}`) : s;
};
export const percent = (v: Value, digits = 2): string => (defined(v) ? fixed(v * 100, digits) : NONE);
export const count = (v: Value): string => (defined(v) ? String(v) : NONE);

/** For tables in files: full precision, empty when undefined. */
export const exact = (v: Value): string => (defined(v) ? String(v) : "");

/** A number typed by the user, with a comma or a point; null when it is not one. */
export function parseNumber(text: string): number | null {
  const t = text.trim().replace("−", "-").replace(",", ".");
  if (!/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(t)) return null;
  return Number(t);
}

/** As short as possible without losing what the user typed. */
export const plain = (v: number): string => String(Number(v.toPrecision(10)));

export const clock = (seconds: number): string => {
  const s = Math.floor(seconds);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

export const UNITS: { id: PitchUnit; label: string; short: string; digits: number }[] = [
  { id: "hertz", label: "Hz", short: "Hz", digits: 1 },
  { id: "semitones", label: "semitones re 100 Hz", short: "st", digits: 2 },
  { id: "mel", label: "mel", short: "mel", digits: 1 },
  { id: "erb", label: "ERB", short: "ERB", digits: 2 },
];
