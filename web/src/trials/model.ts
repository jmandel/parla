// The work on a session: what people decided, and what follows from it. Pure functions.
import { type History, change, startHistory, undo as back } from "../doc/history";
import type { Doubt, DoubtKind, LogEntry, Measurement, Planted, Settings, TrialSettings, Voice, VowelSettings } from "./engine/types";

export { redo, undo } from "../doc/history";

export type Step = "listen" | "order" | "check" | "overview" | "save";

/** What a decision changes. Each trial or vowel named here gets exactly these settings; null: none of its own. */
export interface Patch {
  voice?: Voice | null;
  vowels?: Record<string, VowelSettings>;
  trials?: Record<number, TrialSettings | null>;
  /** Vowels whose LPC order a person has accepted. */
  accepted?: string[];
  /** Vowels whose recommended order was in use when a person judged one of their trials: it stays, whatever is recommended later. */
  pinned?: string[];
}

export interface Decision {
  patch: Patch;
  log: LogEntry[];
  /** Where it was made, to go back there on undo. */
  step: Step;
  trial?: number;
  vowel?: string;
}

export interface Work {
  settings: Settings;
  accepted: Readonly<Record<string, true>>;
  pinned: Readonly<Record<string, true>>;
  decisions: readonly Decision[];
}

export const start = (settings: Settings): History<Work> => startHistory({ settings, accepted: {}, pinned: {}, decisions: [] });

export function apply(w: Work, d: Decision): Work {
  const { voice, vowels, trials, accepted, pinned } = d.patch;
  const settings = { ...w.settings };
  if (voice !== undefined) settings.voice = voice;
  if (vowels) settings.vowels = { ...settings.vowels, ...vowels };
  if (trials) {
    settings.trials = { ...settings.trials };
    for (const [n, s] of Object.entries(trials)) {
      if (s && Object.keys(s).length) settings.trials[Number(n)] = s;
      else delete settings.trials[Number(n)];
    }
  }
  const and = (old: Readonly<Record<string, true>>, more: string[] | undefined) => (more ? { ...old, ...Object.fromEntries(more.map((v) => [v, true as const])) } : old);
  return {
    settings,
    accepted: and(w.accepted, accepted),
    pinned: and(w.pinned, pinned),
    decisions: [...w.decisions, d],
  };
}

/** A decision with the `gesture` of the latest step replaces that step's, so that both are undone at once. */
export function decide(h: History<Work>, d: Decision, gesture: string | null = null): History<Work> {
  const replaces = gesture !== null && gesture === h.gesture && h.past.length > 0;
  return change(h, apply(replaces ? h.past.at(-1)! : h.present, d), gesture);
}

/** The decision that `undo` takes back, and the one that `redo` makes again. */
export const latest = (h: History<Work>): Decision | undefined => (h.past.length ? h.present.decisions.at(-1) : undefined);
export const undone = (h: History<Work>): Decision | undefined => h.future[0]?.decisions.at(-1);
export const futureOf = (h: History<Work>): Decision[] => h.future.map((w) => w.decisions.at(-1)!);

/** The history again from what was saved, so that undo still works after the page was closed. */
export function replay(settings: Settings, decisions: readonly Decision[], future: readonly Decision[] = []): History<Work> {
  let h = start(settings);
  for (const d of [...decisions, ...future]) h = decide(h, d);
  for (const _ of future) h = back(h);
  return h;
}

/** `after` as a patch on `before`. */
export function difference(before: Settings, after: Settings): Patch {
  const patch: Patch = {};
  if (before.voice !== after.voice) patch.voice = after.voice;
  const vowels = Object.entries(after.vowels).filter(([v, s]) => !same(before.vowels[v], s));
  if (vowels.length) patch.vowels = Object.fromEntries(vowels);
  const trials = [...new Set([...Object.keys(before.trials), ...Object.keys(after.trials)])]
    .map(Number)
    .filter((n) => !same(before.trials[n], after.trials[n]))
    .map((n) => [n, after.trials[n] ?? null] as const);
  if (trials.length) patch.trials = Object.fromEntries(trials);
  return patch;
}

/** Equal settings, whatever the order of the keys. */
export function same(a: object | undefined, b: object | undefined): boolean {
  const key = (o: object = {}) => JSON.stringify(Object.entries(o).filter(([, v]) => v !== undefined).sort(([x], [y]) => (x < y ? -1 : 1)));
  return key(a) === key(b);
}

/** The settings of a trial without the marks of a person. */
export function analysisOf({ bad: _, checked: __, ...rest }: TrialSettings = {}): TrialSettings {
  return rest;
}

/** The settings that everything is computed with: a vowel whose order nobody has decided about takes the recommended one. */
export function inForce(w: Work, recommended: Readonly<Record<string, number>>): Settings {
  const open = Object.entries(recommended).filter(([v, n]) => !w.accepted[v] && !w.pinned[v] && w.settings.vowels[v] && w.settings.vowels[v].nlpc !== n);
  if (!open.length) return w.settings;
  return { ...w.settings, vowels: { ...w.settings.vowels, ...Object.fromEntries(open.map(([v, nlpc]) => [v, { ...w.settings.vowels[v]!, nlpc }])) } };
}

/** Accepts settings for a vowel. `shown` are those in force. If they change, trials that were accepted with the old tracks are open again. */
export function vowelPatch(own: Settings, shown: Settings, vowel: string, change: Partial<VowelSettings>, trials: readonly number[]): Patch {
  const next = { ...shown.vowels[vowel]!, ...change };
  const patch: Patch = { accepted: [vowel] };
  if (!same(own.vowels[vowel], next)) patch.vowels = { [vowel]: next };
  if (same(shown.vowels[vowel], next)) return patch;
  const open = trials.filter((n) => own.trials[n]?.checked);
  if (open.length) {
    patch.trials = Object.fromEntries(open.map((n) => {
      const { checked: _, ...rest } = own.trials[n]!;
      return [n, rest];
    }));
  }
  return patch;
}

/** Marks trials bad, or good again. */
export const badPatch = (settings: Settings, trials: readonly number[], bad: boolean): Patch => ({
  trials: Object.fromEntries(trials.map((n) => {
    const { bad: _, checked: __, ...rest } = settings.trials[n] ?? {};
    return [n, bad ? { ...rest, bad: true } : rest];
  })),
});

/** In words, how a trial's settings changed. Empty when they are equal. */
export function describe(before: TrialSettings = {}, after: TrialSettings = {}): string {
  const parts: string[] = [];
  const say = (name: string, a: number | undefined, b: number | undefined, digits: number, none: string) => {
    if (a === b) return;
    const s = (v: number | undefined) => (v === undefined ? none : v.toFixed(digits));
    parts.push(`${name} from ${s(a)} to ${s(b)}`);
  };
  say("vowel onset", before.onset, after.onset, 3, "automatic");
  say("vowel offset", before.offset, after.offset, 3, "automatic");
  say("pre-emphasis", before.preemph, after.preemph, 2, "the vowel's");
  say("amplitude threshold", before.threshold, after.threshold, 4, "the vowel's");
  say("LPC order", before.nlpc, after.nlpc, 0, "the vowel's");
  if (!before.bad !== !after.bad) parts.push(after.bad ? "marked as bad" : "no longer marked as bad");
  if (after.checked && !before.checked) parts.push("accepted");
  return parts.join(", ");
}

// ---- Loudness ----

/** The highest amplitude of a loud trial of the session. A picture scaled by it, or by the trial itself if that is louder,
 * shows a quiet trial as quiet; one knock on the microphone does not flatten the rest. */
export function loudness(peaks: readonly number[]): number {
  const sorted = peaks.toSorted((a, b) => a - b);
  return Math.max(sorted[Math.floor(sorted.length * 0.9)] ?? 1, 1e-6);
}

/** Up to `count` trials of middling amplitude, to compare the others with. */
export const typical = (peaks: readonly { trial: number; peak: number }[], count: number): number[] => {
  const sorted = peaks.toSorted((a, b) => a.peak - b.peak);
  const from = Math.max(0, Math.floor((sorted.length - count) / 2));
  return sorted.slice(from, from + count).map((p) => p.trial);
};

// ---- Along the session ----

/** Trials of one condition that follow one another. */
export interface Phase {
  name: string;
  from: number;
  to: number;
}

/** The phases of a session (baseline, ramp, ...), or null if conditions are mixed trial by trial. */
export function phasesOf(trials: readonly number[], conditions: readonly string[]): Phase[] | null {
  const phases: Phase[] = [];
  trials.forEach((t, i) => {
    const last = phases.at(-1);
    if (last && last.name === conditions[i]) last.to = t;
    else phases.push({ name: conditions[i]!, from: t, to: t });
  });
  return phases.length <= Math.max(8, trials.length / 25) ? phases : null;
}

/** For each point the median of the `width` nearest ones in the row, fewer at the ends. */
export function runningMedian(points: readonly { x: number; y: number }[], width: number): { x: number; y: number }[] {
  const row = points.toSorted((a, b) => a.x - b.x);
  const half = width >> 1;
  return row.map(({ x }, i) => ({ x, y: median(row.slice(Math.max(0, i - half), i + half + 1).map((p) => p.y))! }));
}

export function median(values: readonly number[]): number | null {
  if (!values.length) return null;
  const s = values.toSorted((a, b) => a - b);
  const i = s.length >> 1;
  return s.length % 2 ? s[i]! : (s[i - 1]! + s[i]!) / 2;
}

// ---- The review queue ----

/** Weak doubts are notes: worth knowing at a trial, but no reason to look at it. */
export const isNote = (d: Doubt): boolean => d.confidence < 0.1;

/** What a trial is listed under: its strongest doubt, which is also the one shown first. Each trial counts once. */
export const mainKind = (doubts: readonly Doubt[]): DoubtKind | undefined => (doubts.find((d) => !isNote(d)) ?? doubts[0])?.kind;

/** Trials in the order in which they are visited: those seen keep their places, the rest follows by weight. */
export function arrange(visited: readonly number[], ranked: readonly number[]): number[] {
  const seen = new Set(visited);
  return [...visited, ...ranked.filter((t) => !seen.has(t))];
}

/** The next open trial after `current`, from the start again at the end; null when no other is left. */
export function nextOpen(queue: readonly number[], current: number | null, open: (t: number) => boolean): number | null {
  const at = current === null ? -1 : queue.indexOf(current);
  for (let i = 1; i <= queue.length; i++) {
    const t = queue[(at + i) % queue.length]!;
    if (t !== current && open(t)) return t;
  }
  return null;
}

/** One step along the queue, open or not, without going round. */
export function neighbour(queue: readonly number[], current: number | null, by: 1 | -1): number | null {
  const at = current === null ? -1 : queue.indexOf(current);
  if (at < 0) return queue[by > 0 ? 0 : queue.length - 1] ?? null;
  return queue[at + by] ?? null;
}

// ---- Listening ----

/** Seconds that a listener needs to react: a key pressed sooner after a change means the trial before. */
export const REACTION = 0.4;
/** Silence left between two trials, so that words do not run together. */
export const PAUSE = 0.15;

/** When a trial is heard in a series that plays without the silences. */
export interface Heard {
  trial: number;
  from: number;
  to: number;
}

export function series(trials: readonly { trial: number; length: number }[]): Heard[] {
  let t = 0;
  return trials.map(({ trial, length }) => {
    const from = t;
    t += length + PAUSE;
    return { trial, from, to: from + length };
  });
}

/** Index of what plays at `t`; a pause belongs to the trial before it. */
export function playingAt(all: readonly Heard[], t: number): number {
  let i = 0;
  while (i + 1 < all.length && all[i + 1]!.from <= t) i++;
  return i;
}

/** Index of the trial that a key at `t` means. */
export function meantAt(all: readonly Heard[], t: number): number {
  const i = playingAt(all, t);
  return i > 0 && t - all[i]!.from < REACTION ? i - 1 : i;
}

// ---- A simulated session: what was planted and what became of it ----

/** The lab's usual limit for a wrong measurement. */
const WRONG = 0.1;

export interface Comparison {
  found: Planted[];
  missed: Planted[];
  /** Trials marked as bad for which nothing was planted that calls for it. */
  wronglyMarked: number[];
}

export function compare(all: readonly Planted[], measurements: readonly (Measurement | null)[]): Comparison {
  // The list may also give the truth of trials without an error.
  const planted = all.filter((p) => p.what || p.exclude);
  const by = new Map(measurements.flatMap((m) => (m ? [[m.trial, m] as const] : [])));
  const off = (value: number | null, truth: number | null) => truth !== null && (value === null || Math.abs(value / truth - 1) > WRONG);
  const right = (p: Planted) => {
    const m = by.get(p.trial);
    if (p.exclude) return !!m?.bad;
    return !!m && !m.bad && !off(m.f1, p.f1) && !off(m.f2, p.f2);
  };
  const exclude = new Set(planted.filter((p) => p.exclude).map((p) => p.trial));
  return {
    found: planted.filter(right),
    missed: planted.filter((p) => !right(p)),
    wronglyMarked: [...by.values()].filter((m) => m.bad && !exclude.has(m.trial)).map((m) => m.trial),
  };
}
