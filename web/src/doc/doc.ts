// What the user can change, undo and get back after a reload.
import type { AnnotationTier, DefaultSettings, PitchMethod, PitchSettings, Settings, TierPoint } from "../engine/types";

export interface Doc {
  settings: Settings;
  /** The speaker was chosen, or the suggestion declined. */
  speakerChosen: boolean;
  /** Dynamic range of the spectrogram picture, in dB. */
  dynamicRange: number;
  tiers: AnnotationTier[];
  /** Width of the bands of the long-term average spectrum, in Hz. */
  ltasBandwidth: number;
  /** The pitch analysis for editing; Praat's Manipulation uses raw autocorrelation from 75 to 600 Hz. */
  manipulation: PitchSettings;
  /** null until pitch is first edited. */
  pitchPoints: TierPoint[] | null;
  durationPoints: TierPoint[];
}

export const DYNAMIC_RANGE = 70;

/** Praat 7 starts with filtered autocorrelation. */
const FIRST_METHOD: PitchMethod = "filteredAc";

export function newDoc(defaults: DefaultSettings): Doc {
  return {
    settings: { ...defaults, pitch: defaults.pitch[FIRST_METHOD] },
    speakerChosen: false,
    dynamicRange: DYNAMIC_RANGE,
    tiers: [],
    ltasBandwidth: defaults.ltasBandwidth,
    manipulation: defaults.pitch.rawAc,
    pitchPoints: null,
    durationPoints: [],
  };
}

/** Saved work, with standard values for settings that did not exist yet when it was saved. */
export function complete(saved: Doc, fresh: Doc): Doc {
  const settings = Object.fromEntries(
    Object.entries(fresh.settings).map(([k, v]) => [k, { ...v, ...saved.settings[k as keyof Settings] }]),
  ) as unknown as Settings;
  // The fit method was first a check box, which chose between two of the four.
  const { robustFit, ...cpps } = settings.cpps as Settings["cpps"] & { robustFit?: boolean };
  if (robustFit !== undefined) settings.cpps = { ...cpps, fit: robustFit ? "robustSlow" : "leastSquares" };
  return { ...fresh, ...saved, settings };
}

export type Speaker = "male" | "female" | "child";
export const SPEAKERS: { id: Speaker; label: string; ceiling: number }[] = [
  { id: "male", label: "Adult male", ceiling: 5000 },
  { id: "female", label: "Adult female", ceiling: 5500 },
  { id: "child", label: "Child", ceiling: 8000 },
];

export const withSpeaker = (doc: Doc, speaker: Speaker): Doc => ({
  ...withSetting(doc, "formant", { ceiling: ceilingOf(speaker) }),
  speakerChosen: true,
});

/** Below this median pitch, in Hz, a voice is hardly that of a woman or child. */
const LOW_VOICE = 140;
/** Whether to ask about the speaker: a low voice, and settings for a woman that nobody chose. */
export const asksForMale = (doc: Doc, medianPitch: number | null): boolean =>
  medianPitch !== null && medianPitch < LOW_VOICE && !doc.speakerChosen && speakerFor(doc.settings.formant.ceiling) === "female";

/** The speaker setting is another name for these formant ceilings, so the two cannot disagree. */
export const speakerFor = (ceiling: number) => SPEAKERS.find((s) => s.ceiling === ceiling)?.id ?? null;

export const ceilingOf = (speaker: Speaker) => SPEAKERS.find((s) => s.id === speaker)!.ceiling;

export type SettingsGroup = keyof Settings;

export function withSetting<G extends SettingsGroup>(doc: Doc, group: G, patch: Partial<Settings[G]>): Doc {
  return { ...doc, settings: { ...doc.settings, [group]: { ...doc.settings[group], ...patch } } };
}

export function standardFor<G extends SettingsGroup>(defaults: DefaultSettings, settings: Settings, group: G): Settings[G] {
  if (group === "pitch") return defaults.pitch[settings.pitch.method] as Settings[G];
  if (group === "formant") {
    // Every ceiling that belongs to a speaker is standard.
    const { ceiling } = settings.formant;
    return { ...defaults.formant, ceiling: speakerFor(ceiling) ? ceiling : defaults.formant.ceiling } as Settings[G];
  }
  return (defaults as unknown as Settings)[group];
}

export const isStandard = (a: object, b: object) => JSON.stringify(a) === JSON.stringify(b);
