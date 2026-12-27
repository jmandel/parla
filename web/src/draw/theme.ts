import { useSyncExternalStore } from "react";

const NAMES = ["bg", "ink", "muted", "line", "wave", "accent", "pitch", "formant", "intensity", "halo", "focus"] as const;
/** The CSS custom properties that canvases use. */
export type Theme = Record<(typeof NAMES)[number], string>;

const dark = typeof matchMedia === "undefined" ? null : matchMedia("(prefers-color-scheme: dark)");
let cached: Theme | null = null;

function read(): Theme {
  const style = getComputedStyle(document.documentElement);
  return Object.fromEntries(NAMES.map((n) => [n, style.getPropertyValue(`--${n}`).trim()])) as Theme;
}

export function useTheme(): Theme {
  return useSyncExternalStore(
    (changed) => {
      const f = () => {
        cached = null;
        changed();
      };
      dark?.addEventListener("change", f);
      return () => dark?.removeEventListener("change", f);
    },
    () => (cached ??= read()),
  );
}

const probe = () => document.createElement("canvas").getContext("2d")!;
/** Red, green, blue (0–255) of any CSS colour. */
export function rgb(colour: string): [number, number, number] {
  const g = probe();
  g.fillStyle = colour;
  g.fillRect(0, 0, 1, 1);
  const [r, gr, b] = g.getImageData(0, 0, 1, 1).data;
  return [r!, gr!, b!];
}
