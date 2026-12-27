// One place decides which key does what; each step adds its own.
import { useEffect, useRef } from "react";

/** By `KeyboardEvent.key`, letters in lower case; "digit" gets 0 to 9. */
export type Keys = Partial<Record<string, (digit: number) => void>>;
const active: { current: Keys }[] = [];

export function useKeys(keys: Keys): void {
  const latest = useRef(keys);
  latest.current = keys;
  useEffect(() => {
    active.push(latest);
    return () => void active.splice(active.indexOf(latest), 1);
  }, []);
}

const typing = (el: HTMLElement) => el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.type !== "checkbox");

/** True if a step used the key. */
export function handle(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement;
  if (e.ctrlKey || e.metaKey || e.altKey || typing(el) || el.closest('[role="menu"], dialog')) return false;
  // A control that was reached with Tab keeps the keys that work it.
  if ((e.key === " " || e.key === "Enter") && el.closest("button, a, summary")) return false;
  if (e.repeat && !e.key.startsWith("Arrow")) return false;
  const digit = /^[0-9]$/.test(e.key);
  const name = digit ? "digit" : e.key.length === 1 ? e.key.toLowerCase() : e.key;
  for (const k of [...active].reverse()) {
    const f = k.current[name];
    if (!f) continue;
    f(Number(e.key));
    e.preventDefault();
    return true;
  }
  return false;
}

/** The compact list on "?". */
export const KEY_LIST: [group: string, keys: [key: string, what: string][]][] = [
  ["Everywhere", [["Z", "Undo"], ["Shift Z", "Redo"], ["Ctrl S", "To Save"], ["?", "This list"]]],
  ["Listen", [["Space", "Play, pause"], ["B", "Mark the trial just heard as bad, or take it back"], ["R", "Hear it again"], ["← →", "Trial before, after"], ["Enter", "When all are heard, to LPC order"]]],
  ["LPC order", [["← →", "Another order"], ["↑ ↓", "Another trial"], ["Enter", "Accept the order"], ["Space", "Play the trial"]]],
  ["Check", [
    ["Enter", "What the blue button says"], ["A", "Accept as it is now"], ["1 to 9", "Choose a fix"], ["0", "Back to how it was"], ["B", "Mark as bad and go on"], ["G", "One fix for all with this cause"],
    ["← →", "Trial before, after"], ["Space", "Play the trial"], ["V", "Play the vowel"],
  ]],
  ["Overview", [["Enter", "Check the selected trials; without any, to Save"], ["B", "Mark the selected trials as bad"], ["Escape", "Select nothing"]]],
  ["Save", [["Enter", "Save"]]],
];
