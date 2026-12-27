// What the engine computes for single trials, kept while there is room. Each step asks for what it shows, most urgent first.
import { useEffect, useMemo } from "react";
import { strongest } from "../draw/spectrogram";
import { TileCache } from "../draw/tiles";
import type { SpectrogramData } from "../engine/types";
import { SupersededError } from "../engine/types";
import { CancelledError, type Settings, type Tracks, type TrialView } from "./engine/types";
import { analysisOf, loudness, median, typical } from "./model";
import { infoOf, store, theEngine, useTrials } from "./session";

/** A cancelled call may be made again. */
const quiet = <T,>(p: Promise<T>): Promise<T> =>
  p.catch((e) => {
    throw e instanceof CancelledError ? new SupersededError() : e;
  });

export const spectrograms = new TileCache<SpectrogramData>(300, 3);
export const sounds = new TileCache<Float32Array>(80, 3);
export const views = new TileCache<TrialView>(300, 4);
export const tracks = new TileCache<Tracks>(200, 3);

/** Trial numbers repeat between sessions. */
const here = () => store.get().key;

export const pictureKey = (trial: number) => `${here()}/${trial}`;
export const wantPictures = (trials: number[]) =>
  spectrograms.want(trials.map((t) => ({ key: pictureKey(t), load: () => quiet(theEngine().spectrogram(t)) })));
export const wantSounds = (trials: number[]) => sounds.want(trials.map((t) => ({ key: pictureKey(t), load: () => quiet(theEngine().samples(t)) })));

/** Changes whenever the trial's own track or edges change; marks of a person do not count. */
function settingsKey(settings: Settings, trial: number): string {
  const vowel = infoOf(trial)!.vowel;
  return JSON.stringify([settings.vowels[vowel], analysisOf(settings.trials[trial])]);
}

export const viewKey = (settings: Settings, trial: number) =>
  [pictureKey(trial), settingsKey(settings, trial), store.get().progress.vowelsDone.includes(infoOf(trial)!.vowel)].join("/");
export const wantViews = (settings: Settings, trials: number[]) =>
  views.want(trials.map((t) => ({ key: viewKey(settings, t), load: () => quiet(theEngine().view(t, settings, { prefetch: true })) })));

export const trackKey = (settings: Settings, trial: number, orders: number[]) => [pictureKey(trial), settingsKey(settings, trial), orders].join("/");
export const wantTracks = (settings: Settings, list: { trial: number; orders: number[] }[]) =>
  tracks.want(list.map(({ trial, orders }) => ({ key: trackKey(settings, trial, orders), load: () => quiet(theEngine().orders(trial, settings, orders)) })));

// ---- How loud the session is: all pictures share one scale, so that silence looks like silence.

const peakOf = (peaks: Float32Array) => peaks.reduce((m, v) => Math.max(m, Math.abs(v)), 0);

/** For waveforms: the amplitude that fills the height. */
export function useLoudness(): number {
  const sketches = useTrials((s) => s.sketches);
  const total = useTrials((s) => s.session?.trials.length);
  // Not for every trial that arrives: the pictures would twitch.
  return useMemo(() => loudness([...sketches.values()].map((s) => peakOf(s.peaks))), [Math.floor(sketches.size / 40), sketches.size === total]);
}

const REFERENCES = 7;
/** Enough trials to know a typical one. */
const ENOUGH = 20;
const references = new TileCache<SpectrogramData>(REFERENCES, 3);
let chosen: { session: string | null; trials: number[] } | null = null;

/** For spectrograms: the strongest point (dB) of a typical trial; null until it is known. It stays the same for the session. */
export function useBrightness(): number | null {
  const sketches = useTrials((s) => s.sketches);
  const session = useTrials((s) => s.session);
  references.useVersion();
  if (chosen?.session !== here()) chosen = null;
  if (!chosen && session && sketches.size > 0 && sketches.size >= Math.min(ENOUGH, session.trials.filter((t) => !t.problem).length)) {
    chosen = { session: here(), trials: typical([...sketches.values()].map((s) => ({ trial: s.trial, peak: peakOf(s.peaks) })), REFERENCES) };
  }
  const trials = chosen?.trials;
  useEffect(() => {
    if (trials) references.want(trials.map((t) => ({ key: pictureKey(t), load: () => quiet(theEngine().spectrogram(t)) })));
  }, [trials]);
  if (!trials) return null;
  const loaded = trials.map((t) => references.get(pictureKey(t)));
  if (loaded.some((d, i) => !d && !references.error(pictureKey(trials[i]!)))) return null;
  return median(loaded.flatMap((d) => (d ? [strongest(d)] : []))) ?? 0;
}
