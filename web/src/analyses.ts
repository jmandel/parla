// Keeps the results in the store up to date with the recording, settings, layers and selection.
import { engine, messageOf } from "./engine-instance";
import { type Measurements, SupersededError } from "./engine/types";
import { editedFormants, isAutomatic } from "./doc/doc";
import { opened } from "./opening";
import { type Result, type State, nothing, store } from "./store";

type Kind = "pitch" | "formants" | "intensity" | "measurements" | "spectrum" | "ltas" | "tract" | "ceilings" | "points" | "grid" | "changedGrid";

interface Request {
  /** The result depends on these and nothing else. The first is the recording. */
  on: [id: number, ...unknown[]];
  /** `early` takes a result in which something is still missing. */
  run: (early: (value: unknown) => void) => Promise<unknown>;
}

const wanted: Record<Kind, (s: State) => Request | null> = {
  // In the order in which they are asked for; intensity is ready almost at once.
  intensity: (s) => {
    const id = s.recording?.info.id;
    const settings = s.history?.present.settings.intensity;
    if (id === undefined || !settings || !s.layers.intensity) return null;
    return { on: [id, settings], run: () => engine.intensity(id, settings) };
  },
  pitch: (s) => {
    const id = s.recording?.info.id;
    const settings = s.history?.present.settings.pitch;
    if (id === undefined || !settings || s.mode === "batch") return null;
    return { on: [id, settings], run: () => engine.pitch(id, settings) };
  },
  formants: (s) => {
    const id = s.recording?.info.id;
    const settings = s.history?.present.settings.formant;
    if (id === undefined || !settings || !s.layers.formants) return null;
    return { on: [id, settings], run: async () => ({ ...(await engine.formants(id, settings)), tracked: settings.tracking !== null }) };
  },
  measurements: (s) => {
    if (!s.recording || !s.history || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.info;
    const { settings } = s.history.present;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return { on: [id, settings, from, to], run: (early) => engine.measure(id, settings, from, to, "panel", early) };
  },
  spectrum: (s) => {
    if (!s.recording || !s.spectrumOpen || s.spectrumType === "average" || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.info;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return from === to ? null : { on: [id, from, to], run: () => engine.spectrum(id, from, to) };
  },
  ltas: (s) => {
    const bandwidth = s.history?.present.ltasBandwidth;
    if (!s.recording || !bandwidth || !s.spectrumOpen || s.spectrumType !== "average" || s.mode !== "analyze") return null;
    const { id, duration } = s.recording.info;
    const { from, to } = s.selection ?? { from: 0, to: duration };
    return from === to ? null : { on: [id, bandwidth, from, to], run: () => engine.ltas(id, bandwidth, from, to) };
  },
  tract: (s) => {
    const lpc = s.history?.present.lpc;
    if (!s.recording || !lpc || !s.selection || !s.spectrumOpen || s.spectrumType !== "prediction" || s.mode !== "analyze") return null;
    const { id } = s.recording.info;
    const time = (s.selection.from + s.selection.to) / 2;
    return { on: [id, lpc, time], run: () => engine.vocalTract(id, lpc, time) };
  },
  ceilings: (s) => {
    const settings = s.history?.present.settings.formant;
    if (!s.recording || !settings || !s.ceilingsOpen || !s.selection || s.selection.from === s.selection.to || s.mode !== "analyze") return null;
    const { id } = s.recording.info;
    const { from, to } = s.selection;
    // The stress depends on the time step: that of the formants on the screen, not the 5 ms of an automatic ceiling.
    const timeStep = settings.timeStep ?? (isAutomatic(settings) ? null : settings.windowLength / 4);
    return { on: [id, settings, from, to], run: () => engine.ceilings(id, { ...settings, timeStep }, from, to) };
  },
  points: (s) => {
    const id = s.recording?.info.id;
    const settings = s.history?.present.manipulation;
    if (id === undefined || !settings || s.mode !== "edit" || s.editing !== "pitch") return null;
    return { on: [id, settings], run: () => engine.pitchPoints(id, settings, null) };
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
const FOLLOWS_SELECTION = new Set<Kind>(["measurements", "spectrum", "ltas", "tract", "ceilings"]);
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
