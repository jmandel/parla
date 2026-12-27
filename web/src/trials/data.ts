// What the engine computes for single trials, kept while there is room. Each step asks for what it shows, most urgent first.
import { TileCache } from "../draw/tiles";
import type { SpectrogramData } from "../engine/types";
import { SupersededError } from "../engine/types";
import { CancelledError, type Settings, type Tracks, type TrialView } from "./engine/types";
import { analysisOf } from "./model";
import { infoOf, store, theEngine } from "./session";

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
