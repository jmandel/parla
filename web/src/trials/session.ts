// Everything the person can do. Components call these; nothing else changes the store.
import { useSyncExternalStore } from "react";
import * as player from "../audio/player";
import { claim } from "../claim";
import { messageOf } from "../engine-instance";
import * as disk from "../files";
import type { Opened } from "../files";
import type { History } from "../doc/history";
import { Store } from "../store";
import {
  CancelledError, type Conditions, type LogEntry, type OrderSuggestion, type Planted, type Progress, type Remedy, type Review,
  type SessionInfo, SeveralSessionsError, type Settings, type TrialSettings, type TrialSketch, type TrialsEngine, type Voice, type VowelSettings, applyRemedy,
} from "./engine/types";
import { findSessions } from "./engine/folder";
import {
  type Decision, type Patch, type Step, type Work, analysisOf, arrange, badPatch, decide, describe, difference, futureOf, latest, neighbour, nextOpen,
  inForce, isNote, redo as again, replay, same, undo as back, undone, vowelPatch,
} from "./model";
import * as storage from "./storage";

/** Which of the open trials the queue holds. */
export type Filter = { by: "all" } | { by: "kind"; kind: string; trials: number[] } | { by: "chosen"; trials: number[] };

export interface Listed {
  path: string;
  /** What is known from earlier work on it, if there was any. */
  work: Pick<storage.StoredWork, "trials" | "left"> | null;
}

export interface State {
  session: SessionInfo | null;
  key: string | null;
  example: boolean;
  history: History<Work> | null;
  /** Sentences beside which something is still going on; `fraction` when it is known. */
  busy: { text: string; fraction?: number } | null;
  error: string | null;
  notice: string | null;
  /** Where the session came from. */
  opened: Opened | null;
  /** The files hold orders from earlier work, which count until a person decides otherwise. */
  ordersFromFiles: boolean;
  /** The session's own folder inside it; "" if it is the whole. */
  home: string;
  /** The folder holds several sessions: a list to choose from, with the progress of each. */
  choice: { opened: Opened; sessions: Listed[] } | null;
  /** An address from a link, which is opened only if the person agrees. */
  address: URL | null;
  recents: storage.Recent[];
  progress: Progress;
  review: Review | null;
  /** The settings that the review is about; they may have changed since. */
  reviewOf: Settings | null;
  sketches: ReadonlyMap<number, TrialSketch>;
  suggestions: Readonly<Record<string, OrderSuggestion>>;

  step: Step;
  /** The vowel in the step "LPC order". */
  vowel: string | null;
  /** The trial on display in "Check"; the one that was heard last in "Listen". */
  trial: number | null;
  filter: Filter;
  /** Trials in the order in which they were looked at. */
  visited: number[];
  heard: ReadonlySet<number>;

  events: LogEntry[];
  unblinded: boolean;
  conditions: Conditions | null;
  planted: Planted[] | null;
  /** A trial plays by itself, from this time. */
  playing: { trial: number; from: number } | null;
  /** The series of all trials plays. */
  listening: boolean;
  keys: boolean;
}

const closed = {
  session: null, key: null, example: false, history: null, opened: null, home: "", ordersFromFiles: false, progress: { analysed: 0, total: 0, vowelsDone: [] }, review: null, reviewOf: null,
  sketches: new Map(), suggestions: {}, step: "listen", vowel: null, trial: null, filter: { by: "all" }, visited: [], heard: new Set<number>(),
  events: [], unblinded: false, conditions: null, planted: null, playing: null, listening: false,
} satisfies Partial<State>;

export const store = new Store<State>({ ...closed, choice: null, address: null, busy: null, error: null, notice: null, recents: [], keys: false });
const { get, set } = store;

/** `select` must return a value that is stable while its input is unchanged. */
export function useTrials<U>(select: (s: State) => U): U {
  return useSyncExternalStore(store.subscribe, () => select(store.get()));
}
/** The settings that everything on the page is computed with. */
export const useSettings = (): Settings => useTrials(shownSettings);

let engine: TrialsEngine;
let exampleAddress: string;
export const theEngine = () => engine;

export const report = (e: unknown) => {
  if (!(e instanceof CancelledError)) set({ error: messageOf(e), busy: null });
};
export const dismiss = () => set({ error: null, notice: null });

/** The recommended orders that stand in for a decision. Orders that came with earlier work in the files are left alone. */
const recommended = (s: State): Record<string, number> =>
  s.ordersFromFiles ? {} : Object.fromEntries(Object.entries(s.suggestions).map(([v, x]) => [v, x.nlpc]));
let memo: { work: Work; suggestions: State["suggestions"]; settings: Settings } | null = null;
/** The same object as long as nothing in it changes; so are its `vowels`. */
export function shownSettings(s: State): Settings {
  const work = s.history!.present;
  if (memo?.work === work && memo.suggestions === s.suggestions) return memo.settings;
  let next = inForce(work, recommended(s));
  if (memo && JSON.stringify(memo.settings.vowels) === JSON.stringify(next.vowels)) {
    const old = memo.settings;
    next = old.trials === next.trials && old.voice === next.voice ? old : { ...next, vowels: old.vowels };
  }
  memo = { work, suggestions: s.suggestions, settings: next };
  return next;
}
export const settings = (): Settings => shownSettings(get());
/** What people and files decided. */
const own = (): Settings => get().history!.present.settings;
/** Whether the order in use for a vowel is only recommended. */
const isProvisional = (s: State, vowel: string) => {
  const w = s.history!.present;
  return !w.accepted[vowel] && !w.pinned[vowel] && !s.ordersFromFiles && s.suggestions[vowel] !== undefined;
};
/** Vowels whose order nobody has accepted, with the order in use. */
export const undecided = (s: State): string[] => s.session!.vowels.map((v) => v.vowel).filter((v) => !s.history!.present.accepted[v]);
export const infoOf = (trial: number) => get().session!.trials.find((t) => t.trial === trial);
/** Trials of a vowel with something to analyse. */
export const trialsOf = (vowel: string): number[] => get().session!.vowels.find((v) => v.vowel === vowel)?.trials ?? [];

// ---- Opening and closing

/** `example`: address of the example session, a zip on this site. */
export async function start(e: TrialsEngine, example: string): Promise<void> {
  engine = e;
  exampleAddress = example;
  let shown: Settings | null = null;
  store.subscribe((now, before) => {
    const next = now.history ? shownSettings(now) : null;
    if (next !== shown) {
      shown = next;
      void refresh();
    }
    // Other orders are considered for another voice.
    if (now.session && now.session === before.session && now.history!.present.settings.voice !== before.history!.present.settings.voice) {
      set({ suggestions: {} });
      for (const v of now.session.vowels) void suggest(v.vowel);
    }
    if (now.key && WORK.some((k) => now[k] !== before[k])) void saveSoon();
  });
  addEventListener("pagehide", () => {
    const work = saving && stored(get());
    if (work) storage.saveLeaving(work);
  });
  addEventListener("hashchange", () => void fromHash());
  const recents = await storage.listRecents().catch(() => []);
  set({ recents });
  if (await fromHash()) return;
  const last = storage.lastOpen();
  if (!last || !recents.some((r) => r.key === last)) return;
  const folder = await storage.loadFolder(last).catch(() => undefined);
  // After a restart, the browser gives a folder back only on a click: the list of recent sessions offers it.
  if (folder && !(await disk.needsClick(folder))) await openRecent(last);
}

async function fromHash(): Promise<boolean> {
  if (location.hash === "#sample") {
    await openExample();
    return true;
  }
  try {
    const address = disk.sessionAddress(location.hash);
    if (address) set({ address });
    return address !== null;
  } catch (e) {
    report(e);
    return true;
  }
}
const clearHash = () => location.hash && history.replaceState(null, "", location.pathname + location.search);

/** Opens what the person chose or dropped. */
export async function open(from: Promise<Opened | null>): Promise<void> {
  try {
    const opened = await from;
    if (opened) await openFolder(opened);
  } catch (e) {
    report(e);
  }
}

export async function openFolder(opened: Opened, options: { session?: string; example?: boolean } = {}): Promise<void> {
  stop();
  await saveNow();
  set({ error: null, notice: null, choice: null, address: null, busy: { text: "Reading the files…" } });
  try {
    const session = await engine.open(opened.folder, {
      session: options.session,
      onProgress: (p) => set({ busy: { text: p.trialsFound ? `Reading the files: ${p.trialsFound} trials…` : "Reading the files…", fraction: p.fraction } }),
    });
    const key = await storage.sessionKey(opened.folder, options.session);
    const paths = (await opened.folder.list()).map((f) => f.path);
    const home = options.session ?? findSessions(paths)[0] ?? "";
    const ordersFromFiles = paths.some((p) => /^(wave_viewer_params\.mat|trials\/\d+\.mat)$/.test(home ? p.replace(`${home}/`, "") : p));
    show(session, key, { opened, home, ordersFromFiles }, options, await storage.loadWork(key).catch(() => undefined));
    if (!options.example) clearHash();
    storage.setLastOpen(key);
    try {
      await storage.saveFolder(key, opened.remembered);
      await saveNow();
      await storage.trim();
      set({ recents: await storage.listRecents() });
    } catch (e) {
      set({ notice: `The session is open, but it could not be kept in this browser: ${messageOf(e)} Your decisions are kept; open the folder again to continue.` });
    }
  } catch (e) {
    if (e instanceof SeveralSessionsError) await offer(opened, e.sessions);
    else report(e);
  }
}

async function offer(opened: Opened, paths: string[]): Promise<void> {
  const sessions = await Promise.all(
    paths.map(async (path): Promise<Listed> => {
      const work = await storage.sessionKey(opened.folder, path).then(storage.loadWork).catch(() => undefined);
      return { path, work: work ? { trials: work.trials, left: work.left } : null };
    }),
  );
  engine.close();
  set({ ...closed, choice: { opened, sessions }, busy: null, error: null });
}

/** Follows the analysis of the session that was just opened. */
let follow = () => {};
function listen(): void {
  follow();
  const stops = [
    engine.onProgress((progress) => {
      set({ progress });
      analysed();
    }),
    engine.onSketches((some) => {
      const sketches = new Map(get().sketches);
      for (const s of some) sketches.set(s.trial, s);
      set({ sketches });
    }),
  ];
  follow = () => stops.forEach((f) => f());
}

let which: string | undefined;

function show(session: SessionInfo, key: string, from: Pick<State, "home" | "ordersFromFiles"> & { opened: Opened }, options: { session?: string; example?: boolean }, saved?: storage.StoredWork): void {
  which = options.session;
  const first = session.vowels[0]?.vowel ?? null;
  set({
    ...closed,
    session, key, ...from,
    // Decisions name whole settings, so they also hold on top of files that were changed elsewhere since.
    history: replay(session.settings, saved?.decisions ?? [], saved?.future),
    example: !!options.example || !!saved?.example,
    busy: null,
    error: null,
    notice: session.warnings.length ? session.warnings.join(" ") : null,
    vowel: first,
    events: [entry("software", `opened ${session.name}: ${session.trials.length} trials from ${session.source}`)],
    ...(saved && {
      step: saved.step, vowel: saved.vowel ?? first, trial: saved.trial, visited: saved.visited, heard: new Set(saved.heard), events: saved.events,
      unblinded: saved.unblinded,
    }),
  });
  void claim(key).then((alone) => {
    if (!alone && get().key === key) set((s) => ({ notice: `${s.notice ? `${s.notice} ` : ""}This session is also open in another tab. Work in one of them only: the last decision in either replaces those of the other.` }));
  });
  if (saved?.unblinded) void engine.conditions().then((conditions) => set({ conditions }), report);
  listen();
  if (saved?.trial) engine.focus(saved.trial);
  void refresh();
}

export async function openRecent(key: string): Promise<void> {
  try {
    set({ busy: { text: "Opening…" }, error: null });
    const [folder, work] = await Promise.all([storage.loadFolder(key), storage.loadWork(key)]);
    if (!folder || !work) throw new Error("This session is no longer in the browser. Open its folder again.");
    await openFolder(await disk.reopen(folder), { session: work.session, example: work.example });
  } catch (e) {
    storage.setLastOpen(null);
    report(e);
  }
}

async function fetched(address: string, what: string): Promise<Opened> {
  const mb = (n: number) => (n / 1e6).toFixed(n < 1e7 ? 1 : 0);
  set({ busy: { text: `Downloading ${what}…` }, address: null, error: null });
  return disk.fromWeb(address, (got, total) =>
    set({ busy: { text: `Downloading ${what}: ${mb(got)}${total ? ` of ${mb(total)}` : ""} MB…`, fraction: total ? got / total : undefined } }));
}

export async function openAddress(url: URL): Promise<void> {
  await open(fetched(url.href, `the session from ${url.host}`));
}
export function declineAddress(): void {
  clearHash();
  set({ address: null });
}

export async function openExample(): Promise<void> {
  if (get().example && get().session) return;
  try {
    const known = await storage.storedExample().catch(() => undefined);
    if (known) return await openRecent(known);
    await openFolder(await fetched(exampleAddress, "the example session"), { example: true });
  } catch (e) {
    report(e);
  }
}

/** Puts a copy on disk and goes on with it, so that results can be written beside the files. */
export async function saveCopy(): Promise<void> {
  const { opened, session } = get();
  if (!opened || !session) return;
  try {
    const copy = await disk.saveCopy(opened.folder, (fraction) => set({ busy: { text: "Copying the files…", fraction } }));
    set({ busy: null });
    if (!copy) return;
    if (copy.result.failed) throw new Error(`Copying stopped at ${copy.result.failed.path}: ${copy.result.failed.reason} ${copy.result.written.length} files are in "${copy.result.folder}".`);
    await openFolder(copy.opened, { example: get().example });
    note(`copied the session to the folder ${copy.result.folder}`);
  } catch (e) {
    report(e);
  }
}

export async function closeSession(): Promise<void> {
  stop();
  await saveNow();
  engine.close();
  storage.setLastOpen(null);
  clearHash();
  set({ ...closed, choice: null, error: null, notice: null, recents: await storage.listRecents().catch(() => []) });
}

/** Back to the list of the folder that this session came from. */
export async function otherSessions(): Promise<void> {
  const { opened } = get();
  if (opened) await openFolder(opened);
}

export async function forgetSession(key: string): Promise<void> {
  if (get().key === key) {
    set({ key: null });
    await closeSession();
  }
  await storage.forget(key).catch(report);
  set({ recents: await storage.listRecents().catch(() => []) });
}

// ---- Saving the work in the browser

const WORK = ["history", "step", "vowel", "trial", "visited", "heard", "events", "unblinded"] as const satisfies (keyof State)[];
let warned = false;
let saving = false;
let changed = false;

/** Saves at once; what changes meanwhile is saved right after. */
async function saveSoon(): Promise<void> {
  changed = true;
  if (saving) return;
  saving = true;
  // One action can change several things.
  await null;
  while (changed) {
    changed = false;
    await saveNow();
  }
  saving = false;
}

const stored = (s: State): storage.StoredWork | null =>
  s.key && s.history && s.session
    ? {
        key: s.key, name: s.session.name, opened: Date.now(), session: which, example: s.example, trials: s.session.trials.length,
        left: s.review ? openTrials(s).length : null, decisions: s.history.present.decisions, future: futureOf(s.history), events: s.events, heard: [...s.heard],
        unblinded: s.unblinded, step: s.step, vowel: s.vowel, trial: s.trial, visited: s.visited,
      }
    : null;

async function saveNow(): Promise<void> {
  const work = stored(get());
  if (!work) return;
  try {
    await storage.saveWork(work);
    warned = false;
  } catch (e) {
    if (!warned) set({ error: `Your decisions are not being kept in this browser: ${messageOf(e)} Save the results before you close the page.` });
    warned = true;
  }
}

// ---- What the engine says about the present settings

async function refresh(): Promise<void> {
  const s = get();
  if (!s.history) return;
  try {
    const reviewOf = shownSettings(s);
    const review = await engine.review(reviewOf);
    set((now) => {
      const { filter } = now;
      if (filter.by !== "kind") return { review, reviewOf };
      // A trial that is settled stays in the list that is being worked through.
      const more = ofKind(review, filter.kind).filter((t) => !filter.trials.includes(t));
      return { review, reviewOf, filter: more.length ? { ...filter, trials: [...filter.trials, ...more] } : filter };
    });
  } catch (e) {
    report(e);
  }
}

let resting = false;
let missed = false;
/** After more trials were analysed, a few times per second at most. */
function analysed(): void {
  if (resting) return void (missed = true);
  if (!get().history) return;
  resting = true;
  missed = false;
  setTimeout(() => {
    resting = false;
    if (missed) analysed();
  }, 400);
  void refresh();
  for (const v of get().session!.vowels) void suggest(v.vowel);
}

async function suggest(vowel: string): Promise<void> {
  const { suggestions, history: h } = get();
  if (!h || (suggestions[vowel]?.basedOn ?? 0) >= trialsOf(vowel).filter((t) => !infoOf(t)?.problem).length) return;
  try {
    const found = await engine.suggestOrder(vowel, settings());
    set((s) => ({ suggestions: { ...s.suggestions, [vowel]: { ...found, examples: (s.suggestions[vowel]?.examples.length ?? 0) >= 6 ? s.suggestions[vowel]!.examples : found.examples } } }));
  } catch (e) {
    // Before the first of its trials is analysed there is nothing to suggest.
    if (get().progress.vowelsDone.includes(vowel)) report(e);
  }
}

// ---- The queue

const ofKind = (r: Review, kind: string) => r.queue.filter((q) => q.doubts.some((d) => d.kind === kind && !isNote(d))).map((q) => q.trial);

/** Whether the review still holds: with another setting for a whole vowel, all its doubts are to be found anew. */
export const isReviewed = (s: State): boolean => s.review !== null && s.reviewOf?.vowels === shownSettings(s).vowels;

/** Trials with open doubts, the weightiest first. Trials decided since the review are left out already. */
export function openTrials(s: State): number[] {
  if (!isReviewed(s)) return [];
  const { trials } = s.history!.present.settings;
  return (s.review?.queue ?? []).map((q) => q.trial).filter((t) => !trials[t]?.checked && !trials[t]?.bad);
}

/** The trials to go through, in order: seen ones keep their places. */
export function queueOf(s: State): number[] {
  const { filter } = s;
  if (filter.by === "chosen") return filter.trials;
  if (filter.by === "all") return arrange(s.visited, openTrials(s));
  const inside = new Set(filter.trials);
  return arrange(s.visited.filter((t) => inside.has(t)), openTrials(s).filter((t) => inside.has(t)));
}

const isOpen = (s: State) => {
  const left = new Set(openTrials(s));
  // Trials that a person picked are all gone through, whether in doubt or not.
  if (s.filter.by === "chosen") return (t: number) => !s.history!.present.settings.trials[t]?.checked && !s.history!.present.settings.trials[t]?.bad;
  return (t: number) => left.has(t);
};
export const nextTrial = (s: State): number | null => nextOpen(queueOf(s), s.trial, isOpen(s));

/** The next `count` trials to come, for computing them ahead. */
export function upcoming(s: State, count: number): number[] {
  const queue = queueOf(s);
  const open = isOpen(s);
  const all: number[] = [];
  for (let t = nextOpen(queue, s.trial, open); t !== null && all.length < count && !all.includes(t); t = nextOpen(queue, t, open)) if (t !== s.trial) all.push(t);
  return all;
}

export function goTo(trial: number | null): void {
  stop();
  if (trial === null) return set({ trial: null });
  const s = get();
  set({ trial, step: "check", visited: s.visited.includes(trial) ? s.visited : [...s.visited, trial] });
  engine.focus(trial, upcoming(get(), 4));
}
export const move = (by: 1 | -1) => {
  const s = get();
  const to = neighbour(queueOf(s), s.trial, by);
  if (to !== null) goTo(to);
};

export function setStep(step: Step): void {
  stop();
  set({ step });
  if (step !== "check") return;
  const s = get();
  // Where checking was left, not what was heard last.
  const last = s.visited.at(-1);
  const all = { ...s, filter: { by: "all" as const }, trial: last ?? null };
  set({ filter: all.filter });
  goTo(last !== undefined && isOpen(all)(last) ? last : nextTrial(all));
}
/** The first vowel without an accepted order, else the one shown last. */
export function chooseOrder(): void {
  const { session, history: h, vowel } = get();
  stop();
  set({ step: "order", vowel: session!.vowels.find((v) => !h!.present.accepted[v.vowel])?.vowel ?? vowel });
}
export function showVowel(vowel: string): void {
  stop();
  set({ step: "order", vowel });
}
export function setFilter(filter: Filter): void {
  set({ filter, step: "check" });
  const s = get();
  const queue = queueOf(s);
  if (s.trial === null || !queue.includes(s.trial) || filter.by === "chosen") goTo(queue.find(isOpen(s)) ?? queue[0] ?? null);
}
export const chooseKind = (kind: string) => setFilter({ by: "kind", kind, trials: ofKind(get().review!, kind) });

// ---- Decisions

const entry = (by: LogEntry["by"], action: string, more: Partial<LogEntry> = {}): LogEntry => ({ time: new Date().toISOString(), by, action, ...more });

/** The order with which these trials were judged is written down, so that a later recommendation does not change it unseen. */
function pin(patch: Patch, log: LogEntry[], trials: number[]): void {
  const s = get();
  const vowels = [...new Set(trials.map((t) => infoOf(t)!.vowel))].filter((v) => isProvisional(s, v) && !patch.accepted?.includes(v));
  if (!vowels.length) return;
  const shown = shownSettings(s);
  patch.vowels = { ...Object.fromEntries(vowels.map((v) => [v, shown.vowels[v]!])), ...patch.vowels };
  patch.pinned = vowels;
  log.push(...vowels.map((vowel) => entry("software", `used the recommended LPC order ${shown.vowels[vowel]!.nlpc}, not accepted by a person yet`, { vowel })));
}

function act(patch: Patch, log: LogEntry[], where: { trial?: number; vowel?: string } = {}, gesture: string | null = null): void {
  const { history: h, step } = get();
  if (h) set({ history: decide(h, { patch, log, step, ...where }, gesture) });
}

/** New settings for the trial on display. The suggestion is named in the log if it was one. */
export function setTrial(trial: number, next: TrialSettings, suggestion?: string): void {
  const h = get().history!;
  const gesture = `trial ${trial}`;
  // Several tries at one trial are one step, described from where they began.
  const joins = h.gesture === gesture && h.past.length > 0;
  const start = (joins ? h.past.at(-1)! : h.present).settings.trials[trial];
  // Back where the visit began: then there was no decision.
  if (same(start, next)) return joins ? set({ history: back(h) }) : undefined;
  const patch: Patch = { trials: { [trial]: next } };
  const log = [entry("person", describe(start, next), { trial, suggestion })];
  if (joins) {
    // The pin made by the step that this one replaces.
    const { vowels, pinned } = latest(h)!.patch;
    if (pinned) {
      Object.assign(patch, { vowels, pinned });
      log.push(...latest(h)!.log.filter((e) => e.by === "software"));
    }
  }
  pin(patch, log, [trial]);
  act(patch, log, { trial }, gesture);
}

/** Accepts the trial as it is and goes on. */
export function accept(trial: number): void {
  const old = settings().trials[trial] ?? {};
  if (!old.bad && !old.checked) {
    const doubts = get().review?.queue.find((q) => q.trial === trial)?.doubts.filter((d) => !isNote(d)) ?? [];
    const taken = get().history!.gesture === `trial ${trial}` ? latest(get().history!)?.log[0]?.suggestion : undefined;
    setTrial(trial, { ...old, checked: true }, taken ?? (doubts.length ? `Doubt: ${doubts.map((d) => d.reason).join("; ")}` : undefined));
  }
  goOn();
}
export function goOn(): void {
  const s = get();
  const next = nextTrial(s);
  if (next !== null) return goTo(next);
  if (s.filter.by === "all") return goTo(null);
  set({ filter: { by: "all" } });
  goTo(nextTrial(get()));
}

export function markBad(trials: number[], bad: boolean): void {
  if (!trials.length) return;
  const action = bad ? "marked as bad" : "no longer marked as bad";
  act(badPatch(settings(), trials, bad), trials.map((trial) => entry("person", action, { trial })), trials.length === 1 ? { trial: trials[0] } : {});
}

export function setVowel(vowel: string, change: Partial<VowelSettings>, suggestion?: string): void {
  const old = own().vowels[vowel]!;
  const next = { ...settings().vowels[vowel]!, ...change };
  const names = { nlpc: "LPC order", threshold: "amplitude threshold", preemph: "pre-emphasis", window: "window" } as const;
  const changes = (Object.keys(names) as (keyof VowelSettings)[])
    .filter((k) => next[k] !== old[k])
    .map((k) => `${names[k]} from ${old[k]} to ${next[k]}`);
  const action = `accepted LPC order ${next.nlpc}${changes.length ? `: ${changes.join(", ")}` : ""}`;
  act(vowelPatch(own(), settings(), vowel, change, trialsOf(vowel)), [entry("person", action, { vowel, suggestion })], { vowel });
}
/** Accepts the orders in use, as one decision. */
export function acceptOrders(vowels: string[]): void {
  const s = get();
  const shown = settings();
  const patches = vowels.map((v) => vowelPatch(own(), shown, v, {}, trialsOf(v)));
  act(
    { accepted: vowels, vowels: Object.assign({}, ...patches.map((p) => p.vowels)) },
    vowels.map((vowel) => entry("person", `accepted LPC order ${shown.vowels[vowel]!.nlpc}`, { vowel, suggestion: s.suggestions[vowel] && `Recommended: ${s.suggestions[vowel].nlpc}. ${s.suggestions[vowel].reason}` })),
    { trial: s.trial ?? undefined },
  );
}

export function setVoice(voice: Voice | null): void {
  act({ voice }, [entry("person", `set the voice to ${voice}`)]);
}

/** One decision for trials that share a cause. */
export function applyToGroup(remedy: Remedy, trials: number[], title: string): void {
  const where = { trial: get().trial ?? undefined };
  if (remedy.kind === "vowel") {
    const { accepted, ...patch } = vowelPatch(own(), settings(), remedy.vowel, remedy.settings, trialsOf(remedy.vowel));
    // Changing a threshold is not a judgement of the order, but it is made with the order in use.
    patch.pinned = accepted;
    act(patch, [entry("person", `applied to all ${trials.length} trials: ${remedy.reason}`, { vowel: remedy.vowel, suggestion: title })], where);
  } else {
    const before = own();
    const patch = difference(before, applyRemedy(before, remedy));
    const log = Object.entries(remedy.settings).map(([n, after]) =>
      entry("person", describe(before.trials[Number(n)], after) || "kept", { trial: Number(n), suggestion: `${title}: ${remedy.reason}` }));
    pin(patch, log, trials);
    act(patch, log, where);
  }
}

export async function acceptRecommended(): Promise<void> {
  try {
    set({ busy: { text: "Applying the recommended settings…" } });
    const before = own();
    const { settings: after, log } = await engine.recommended(before);
    set({ busy: null });
    if (own() !== before) return;
    const patch = difference(before, after);
    // Accepting everything includes the orders that were recommended and were in use already.
    patch.accepted = get().session!.vowels.map((v) => v.vowel);
    act(patch, [entry("person", "accepted all recommended settings"), ...log]);
    const count = (o: object | undefined) => Object.keys(o ?? {}).length;
    set({ notice: `LPC order set for ${count(patch.vowels)} vowels and fixes applied to ${count(patch.trials)} trials. Undo takes it all back.` });
  } catch (e) {
    report(e);
  }
}

/** Goes back to where the decision was made. */
function step(move: typeof back<Work>, which: Decision | undefined): void {
  const h = get().history;
  if (!h || !which) return;
  set({ history: move(h), step: which.step, ...(which.vowel && { vowel: which.vowel }) });
  if (which.trial && which.step === "check") goTo(which.trial);
  else if (which.trial) set({ trial: which.trial });
}
export const undo = () => step(back, get().history ? latest(get().history!) : undefined);
export const redo = () => step(again, get().history ? undone(get().history!) : undefined);

/** What cannot be undone, for the log. */
export const note = (action: string) => set((s) => ({ events: [...s.events, entry("person", action)] }));
export const hear = (trials: number[]) => {
  const { heard } = get();
  const fresh = trials.filter((t) => !heard.has(t));
  if (fresh.length) set({ heard: new Set([...heard, ...fresh]) });
};

export async function showConditions(): Promise<void> {
  try {
    const conditions = await engine.conditions();
    set({ conditions, unblinded: true });
    note(`showed the conditions, with ${openTrials(get()).length} trials still to be checked`);
  } catch (e) {
    report(e);
  }
}

/** The whole log in order of time. */
export const wholeLog = (): LogEntry[] => {
  const s = get();
  const shown = shownSettings(s);
  const now = new Date().toISOString();
  const provisional = s.session!.vowels.filter((v) => isProvisional(s, v.vowel)).map(({ vowel }): LogEntry =>
    ({ time: now, by: "software", action: `used the recommended LPC order ${shown.vowels[vowel]!.nlpc}, not accepted by a person`, vowel, suggestion: s.suggestions[vowel]!.reason }));
  return [...s.events, ...s.history!.present.decisions.flatMap((d) => d.log), ...provisional].sort((a, b) => (a.time < b.time ? -1 : a.time > b.time ? 1 : 0));
};

/** The same analysis, whatever a person said about the trial. */
export const isUntouched = (t: TrialSettings | undefined) => Object.keys(analysisOf(t)).length === 0;

// ---- Playing

export function stop(): void {
  if (!get().playing) return;
  player.stop();
  set({ playing: null });
}

export async function play(trial: number, range?: { from: number; to: number }): Promise<void> {
  const { session } = get();
  if (!session) return;
  try {
    const samples = await engine.samples(trial);
    const rate = session.sampleRate;
    const sound = range ?? get().sketches.get(trial)?.sound ?? { from: 0, to: samples.length / rate };
    const from = Math.max(0, Math.round(sound.from * rate));
    const part = samples.slice(from, Math.round(sound.to * rate));
    set({ playing: { trial, from: from / rate } });
    await player.play([part], rate, () => set({ playing: null }));
  } catch (e) {
    set({ playing: null });
    report(e);
  }
}
