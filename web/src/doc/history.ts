// Undo and redo over immutable values.

export interface History<T> {
  past: T[];
  present: T;
  future: T[];
  /** The gesture or field that made the latest step; more changes from it join that step. */
  gesture: string | null;
}

const LIMIT = 500;

export const startHistory = <T>(present: T): History<T> => ({ past: [], present, future: [], gesture: null });

/** Record a change. Consecutive changes with the same `gesture` are undone together. */
export function change<T>(h: History<T>, next: T, gesture: string | null = null): History<T> {
  if (next === h.present) return h;
  if (gesture !== null && gesture === h.gesture) return { ...h, present: next, future: [] };
  return { past: [...h.past, h.present].slice(-LIMIT), present: next, future: [], gesture };
}

/** The gesture is over: the next change starts a new step. */
export const endGesture = <T>(h: History<T>): History<T> => (h.gesture === null ? h : { ...h, gesture: null });

export function undo<T>(h: History<T>): History<T> {
  const previous = h.past.at(-1);
  if (previous === undefined) return h;
  return { past: h.past.slice(0, -1), present: previous, future: [h.present, ...h.future], gesture: null };
}

export function redo<T>(h: History<T>): History<T> {
  const [next, ...rest] = h.future;
  if (next === undefined) return h;
  return { past: [...h.past, h.present], present: next, future: rest, gesture: null };
}
