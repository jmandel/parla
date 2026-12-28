// Keeps the results in the store up to date with the recording, settings, layers and selection.
import { engine, messageOf } from "./engine-instance";
import { type Measurements, SupersededError } from "./engine/types";
import { editedFormants, isAutomatic, moreSettings, praatFormants, untracked } from "./doc/doc";
import { opened } from "./opening";
import { measuring } from "./sound/corrections";
import { contourSettings, fit, pitchPointsOf } from "./sound/fit";
import { type Result, type ShownFormants, type State, nothing, store } from "./store";

type Kind = "pitch" | "pitchFit" | "pulseFit" | "candidates" | "pulses" | "formants" | "intensity" | "measurements" | "spectrum" | "ltas" | "trend" | "more" | "gne" | "tract" | "ceilings" | "points" | "grid" | "changedGrid";

/** The glottal-to-noise excitation ratio takes about a fifth of the time that was spoken: up to this many seconds it is not waited for. */
export const GNE_AT_ONCE = 10;
export const rangeKey = (id: number, from: number, to: number) => `${id} ${from} ${to}`;

interface Request {
  /** The result depends on these and nothing else. The first is the recording. */
  on: [id: number, ...unknown[]];
  /** `early` takes a result in which something is still missing. */
  run: (early: (value: unknown) => void) => Promise<unknown>;
}

const wanted: Record<Kind, (s: State) => Request | null> = {
  // In the order in which they are asked for; intensity is ready almost at once.
  intensity: (s) => {
    const id = s.recording?.analysed.id;
    const settings = s.history?.present.settings.intensity;
    if (id === undefined || !settings || !s.layers.intensity) return null;
    return { on: [id, settings], run: () => engine.intensity(id, settings) };
  },
  pitch: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d || s.mode === "batch") return null;
    const settings = d.settings.pitch;
    return {
      on: [id, settings, d.pitchEdits],
      run: async () => {
        const fitted = await fit.pitch(id, d);
        return fitted ? engine.editedPitch(id, settings, fitted.edits) : engine.pitch(id, settings);
      },
    };
  },
  pitchFit: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d?.pitchEdits || s.mode === "batch") return null;
    return { on: [id, d.settings.pitch, d.pitchEdits], run: () => fit.pitch(id, d) };
  },
  pulseFit: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d?.pulseEdits || s.mode !== "analyze") return null;
    return { on: [id, d.settings.voice, d.pulseEdits], run: () => fit.pulses(id, d) };
  },
  candidates: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d || s.correcting !== "pitch" || s.mode !== "analyze") return null;
    const { from, to } = s.view;
    const settings = d.settings.pitch;
    return { on: [id, settings, d.pitchEdits, from, to], run: async () => engine.pitchCandidates(id, settings, (await fit.pitch(id, d))?.edits ?? null, from, to) };
  },
  pulses: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d || s.correcting !== "pulses" || s.mode !== "analyze") return null;
    const { from, to } = s.view;
    const settings = d.settings.voice;
    return { on: [id, settings, d.pulseEdits, from, to], run: async () => engine.pulses(id, settings, (await fit.pulses(id, d))?.edits ?? null, from, to) };
  },
  formants: (s) => {
    const id = s.recording?.analysed.id;
    const settings = s.history?.present.settings.formant;
    if (id === undefined || !settings || !s.layers.formants) return null;
    const { audapter, tracking } = settings;
    if (!audapter && !tracking) return { on: [id, settings], run: async (): Promise<ShownFormants> => ({ ...(await engine.formants(id, settings)), tracked: false, behind: null, refused: null }) };
    // What the lines are compared with, or chosen from.
    const dots = audapter ? praatFormants(settings) : untracked(settings);
    return {
      on: [id, settings],
      // One after the other: a second request for formants takes the place of the first.
      run: async (): Promise<ShownFormants> => {
        const behind = await engine.formants(id, dots);
        try {
          return { ...(await engine.formants(id, settings)), tracked: true, behind, refused: null };
        } catch (e) {
          if (e instanceof SupersededError || audapter) throw e;
          // Praat refuses to track where a frame has too few formants. The dots show where.
          return { ...behind, tracked: true, behind, refused: messageOf(e) };
        }
      },
    };
  },
  measurements: (s) => {
    if (!s.recording || !s.history || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const d = s.history.present;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return {
      on: [id, d.settings, d.pitchEdits, d.pulseEdits, from, to],
      run: async (early) => engine.measure(id, await measuring(fit, id, d), from, to, "panel", early),
    };
  },
  spectrum: (s) => {
    if (!s.recording || !s.spectrumOpen || s.spectrumType === "average" || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return from === to ? null : { on: [id, from, to], run: () => engine.spectrum(id, from, to) };
  },
  ltas: (s) => {
    const d = s.history?.present;
    if (!s.recording || !d || !s.spectrumOpen || s.spectrumType !== "average" || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    if (from === to) return null;
    const { ltasOf, ltasBandwidth } = d;
    return {
      on: [id, ltasBandwidth, ltasOf, d.more, from, to],
      run: () => {
        const { voicedLtas } = moreSettings(d);
        if (ltasOf === "all") return engine.ltas(id, ltasBandwidth, from, to);
        return ltasOf === "voice" ? engine.voicedLtas(id, voicedLtas, from, to) : engine.harmonicLtas(id, voicedLtas, from, to);
      },
    };
  },
  trend: (s) => {
    const d = s.history?.present;
    if (!s.recording || !d || !s.spectrumOpen || !s.moreSpectrum || s.spectrumType !== "average" || d.ltasOf === "harmonics" || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return from === to ? null : { on: [id, d.more, d.ltasBandwidth, d.ltasOf, from, to], run: () => engine.trendLine(id, d.more.ltas.trend, moreSettings(d), from, to) };
  },
  more: (s) => {
    const d = s.history?.present;
    const what = s.spectrumType === "prediction" ? null : s.spectrumType === "average" ? "ltas" : "spectrum";
    if (!s.recording || !d || !what || !s.spectrumOpen || !s.moreSpectrum || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return from === to ? null : { on: [id, what, d.more, d.ltasBandwidth, d.ltasOf, from, to], run: () => engine.measureMore(id, moreSettings(d), from, to, [what], "more") };
  },
  gne: (s) => {
    const d = s.history?.present;
    if (!s.recording || !d || !s.moreVoice || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.analysed;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    if (from === to || (to - from > GNE_AT_ONCE && s.gneFor !== rangeKey(id, from, to))) return null;
    return { on: [id, d.more.gne, from, to], run: () => engine.measureMore(id, moreSettings(d), from, to, ["gne"], "gne") };
  },
  tract: (s) => {
    const lpc = s.history?.present.lpc;
    if (!s.recording || !lpc || !s.selection || !s.spectrumOpen || s.spectrumType !== "prediction" || s.mode !== "analyze") return null;
    const { id } = s.recording.analysed;
    const time = (s.selection.from + s.selection.to) / 2;
    return { on: [id, lpc, time], run: () => engine.vocalTract(id, lpc, time) };
  },
  ceilings: (s) => {
    const settings = s.history?.present.settings.formant;
    if (!s.recording || !settings || !s.ceilingsOpen || !s.selection || s.selection.from === s.selection.to || s.mode !== "analyze") return null;
    const { id } = s.recording.analysed;
    const { from, to } = s.selection;
    // The stress depends on the time step: that of the formants on the screen, not the 5 ms of an automatic ceiling.
    const timeStep = settings.timeStep ?? (isAutomatic(settings) ? null : settings.windowLength / 4);
    return { on: [id, settings, from, to], run: () => engine.ceilings(id, { ...settings, timeStep }, from, to) };
  },
  points: (s) => {
    const id = s.recording?.analysed.id;
    const d = s.history?.present;
    if (id === undefined || !d || s.mode !== "edit" || s.editing !== "pitch") return null;
    return { on: [id, contourSettings(d), d.pitchEdits], run: () => pitchPointsOf(id, d) };
  },
  grid: (s) => {
    const id = s.recording?.info.id;
    const settings = s.history && editedFormants(s.history.present);
    if (id === undefined || !settings || s.mode !== "edit" || s.editing !== "formants") return null;
    return { on: [id, settings], run: () => engine.formantGrid(id, settings) };
  },
  changedGrid: (s) => {
    const edit = s.history?.present.formantEdit;
    // Only for the points that the result was made with.
    if (!edit || s.changed?.edit !== edit || s.mode !== "edit" || s.editing !== "formants") return null;
    const { id } = s.changed;
    return { on: [id, edit.settings], run: () => engine.formantGrid(id, edit.settings, "result") };
  },
};

/** While a selection is dragged, it is measured when it rests this long, not at every step. */
const REST_MS = 80;
const FOLLOWS_SELECTION = new Set<Kind>(["measurements", "spectrum", "ltas", "trend", "more", "gne", "tract", "ceilings"]);
let selected = 0;
let resting: ReturnType<typeof setTimeout> | undefined;

const latest = new Map<Kind, unknown[]>();
const same = (a: unknown[] | undefined, b: unknown[]) => a?.length === b.length && a.every((x, i) => Object.is(x, b[i]));
const put = (kind: Kind, r: Result<unknown>) => store.set({ [kind]: r } as Partial<State>);

function noteMedian({ from, to, pitch }: Measurements): void {
  if (from === 0 && to === store.get().recording?.info.duration) store.set({ medianPitch: pitch.hertz.median });
}

function update(s: State, before?: State): void {
  if (before && s.selection !== before.selection) {
    const now = performance.now();
    clearTimeout(resting);
    // The first change after a pause, such as a click, is measured at once.
    resting = now - selected < REST_MS ? setTimeout(() => (resting = undefined, update(store.get())), REST_MS) : undefined;
    selected = now;
  }
  for (const kind of Object.keys(wanted) as Kind[]) {
    if (resting !== undefined && FOLLOWS_SELECTION.has(kind)) continue;
    const request = wanted[kind](s);
    const before = latest.get(kind);
    if (!request) {
      if (before) {
        latest.delete(kind);
        put(kind, nothing);
      }
      continue;
    }
    if (same(before, request.on)) continue;
    latest.set(kind, request.on);
    const kept = before?.[0] === request.on[0] ? store.get()[kind].value : null;
    put(kind, { value: kept, error: null, pending: true });
    const current = () => latest.get(kind) === request.on;
    // Once the recording is shown and measured (or, in Edit, its points are there), it opened well.
    const finish = (r: Result<unknown>) => {
      put(kind, r);
      if (kind === "measurements" || kind === "points" || kind === "grid") opened();
    };
    request.run((value) => current() && put(kind, { value, error: null, pending: true })).then(
      (value) => {
        if (!current()) return;
        finish({ value, error: null, pending: false });
        if (kind === "measurements") noteMedian(value as Measurements);
      },
      (e) => {
        if (current() && !(e instanceof SupersededError)) finish({ value: null, error: messageOf(e), pending: false });
      },
    );
  }
}

export function startAnalyses(): () => void {
  update(store.get());
  return store.subscribe(update);
}
