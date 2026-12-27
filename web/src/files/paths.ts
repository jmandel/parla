// Names of files, from sources that may be hostile.
import { FolderError } from "./types";

/** The path with "/" between names. Refuses anything that could lead out of the folder. */
export function safePath(path: string): string {
  const p = path.replaceAll("\\", "/");
  const parts = p.split("/");
  if (p.startsWith("/") || /^[a-z]:/i.test(p) || p.includes("\0") || parts.some((s) => s === "" || s === "." || s === "..")) {
    throw new FolderError(`This zip is not safe to open: it contains the path "${path.slice(0, 100)}".`);
  }
  return p;
}

export const RESULTS = /^praatrs-\d{4}-\d{2}-\d{2}(-\d+)?$/;

/** Hidden files, what macOS adds to zips, and results that praatrs wrote earlier. */
export const leftOut = (path: string) => path.split("/").some((p, i, all) => p.startsWith(".") || p === "__MACOSX" || (i < all.length - 1 && RESULTS.test(p)));

const two = (n: number) => String(n).padStart(2, "0");
export const resultsName = (d = new Date()) => `praatrs-${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;

/** `name`, or `name-2`, `name-3` … if there is one already. File systems may ignore case. */
export function freeName(name: string, taken: Iterable<string>): string {
  const lower = new Set([...taken].map((t) => t.toLowerCase()));
  for (let i = 1; ; i++) {
    const candidate = i === 1 ? name : `${name}-${i}`;
    if (!lower.has(candidate.toLowerCase())) return candidate;
  }
}
