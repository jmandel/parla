// Correcting the pitch and the pulses by hand, as in Praat's PitchEditor and PointEditor.
import { edit, notify, report } from "../actions";
import { engine } from "../engine-instance";
import type { PitchChange, PitchData, PitchStep, PulseChange } from "../engine/types";
import { type State, store } from "../store";
import { type Plot, type View, span } from "../view/timeline";
import { withLost } from "./corrections";
import { fit } from "./fit";

const { get, set } = store;

// ---- The picture

/** Hz at the top of the picture while pitch is corrected: room for an octave above the contour. It stands still meanwhile. */
let top = 0;
function highest(pitch: PitchData | null): number {
  let most = 0;
  for (const v of pitch?.hz ?? []) if (v > most) most = v;
  return most;
}
const roomFor = (pitch: PitchData | null): number => Math.min(get().history!.present.settings.pitch.ceiling, Math.ceil((2.2 * highest(pitch)) / 50) * 50);
export function toggleCorrecting(what: NonNullable<State["correcting"]>): void {
  const s = get();
  top = roomFor(s.pitch.value);
  set({ correcting: s.correcting === what ? null : what });
}
export const correctionScale = (pitch: PitchData | null) => {
  // A link opens a recording like this before it is analysed.
  top ||= roomFor(pitch);
  return { lo: 0, hi: Math.max(top, highest(pitch) * 1.05, 50) };
};

/** From this distance in pixels between frames or pulses on, each can be told from the next and be chosen. */
export const APART = 2.5;
export const apart = (dx: number, view: View, plot: Plot) => (dx / span(view)) * plot.width >= APART;

// ---- Pitch

const WHERE: Partial<Record<Extract<PitchChange, { move: unknown }>["move"], string>> = {
  octaveUp: "an octave higher", octaveDown: "an octave lower", fifthUp: "a fifth higher", fifthDown: "a fifth lower", voice: "with a voice",
};
const frames = (n: number) => (n === 1 ? "1 frame" : `${n} frames`);

/** Changes wait for each other, because each starts from what the last one left. */
let queue: Promise<unknown> = Promise.resolve();
const next = (f: () => Promise<void>) => void (queue = queue.then(f).catch(report));

export const correctPitch = (change: PitchChange): void =>
  next(async () => {
    for (;;) {
      const { recording, history } = get();
      if (!recording || !history) return;
      const d = history.present;
      const { id } = recording.analysed;
      const fitted = await fit.pitch(id, d);
      const r = await engine.changePitch(id, d.settings.pitch, fitted?.edits ?? null, change);
      if (get().history?.present !== d) continue;
      if (r.changed) edit((x) => ({ ...x, pitchEdits: withLost(r.edits, fitted?.lost ?? []) }));
      if ("move" in change && WHERE[change.move] && r.without) notify(`${frames(r.without)} ${r.without === 1 ? "has" : "have"} no candidate ${WHERE[change.move]}.`);
      return;
    }
  });

/** The selection, or everything. */
export function movePitch(move: Extract<PitchChange, { move: unknown }>["move"]): void {
  const { selection, recording } = get();
  const { from, to } = selection ?? { from: 0, to: recording!.info.duration };
  if (from < to) return correctPitch({ move, from, to });
  // At the cursor, the frame there: half a time step on each side.
  const half = (get().pitch.value?.axis.dx ?? 0) / 2;
  correctPitch({ move, from: from - half, to: from + half });
}

export const addPitchStep = (step: PitchStep) =>
  edit((d) => ({ ...d, pitchEdits: { corrections: d.pitchEdits?.corrections ?? [], steps: [...(d.pitchEdits?.steps ?? []), step] } }));

export const uncorrectPitch = () => edit((d) => ({ ...d, pitchEdits: null }));

// ---- Pulses

export const correctPulses = (change: PulseChange): void =>
  next(async () => {
    for (;;) {
      const { recording, history } = get();
      if (!recording || !history) return;
      const d = history.present;
      const { id } = recording.analysed;
      const fitted = await fit.pulses(id, d);
      const r = await engine.changePulses(id, d.settings.voice, fitted?.edits ?? null, change);
      if (get().history?.present !== d) continue;
      if (!r.changed) return;
      const removed = [...r.edits.removed, ...(fitted?.lost ?? [])].sort((a, b) => a - b);
      edit((x) => ({ ...x, pulseEdits: removed.length || r.edits.added.length ? { removed, added: r.edits.added } : null }));
      return;
    }
  });
export const uncorrectPulses = () => edit((d) => ({ ...d, pulseEdits: null }));
