// What the user can change, undo and get back after a reload.
import type { AnnotationTier, AutomaticCeiling, EditStep, PitchEdits, PulseEdits, CeilingChoice, DefaultSettings, FormantSettings, LpcSettings, MfccSettings, MoreSettings, PitchMethod, PitchSettings, Settings, TierPoint } from "../engine/types";

export type Picture = "spectrogram" | "bark" | "mel" | "cochleagram" | "mfcc";

export interface Doc {
  /** What was done to the opened recording. Everything else in the document belongs to the result. */
  sound: EditStep[];
  /** From 0: the channel that is analysed; null = the mean of all, as in Praat. */
  channel: number | null;
  /** What the steps paste, append and add, by the names that they use. */
  sources: SoundSources;
  /** Corrections by hand of the pitch analysis (`settings.pitch`), and of the pulses of the voice analysis (`settings.voice`). */
  pitchEdits: PitchEdits | null;
  pulseEdits: PulseEdits | null;
  settings: Settings;
  /** The speaker was chosen, or the suggestion declined. */
  speakerChosen: boolean;
  /** What the picture shows, and the settings of the others. */
  picture: Picture;
  auditory: DefaultSettings["auditory"] & { mfcc: MfccSettings };
  /** For bands, slopes and the like of spectra. The bandwidth of the long-term average is `ltasBandwidth`. */
  more: MoreSettings;
  ltasOf: "all" | "voice" | "harmonics";
  /** Dynamic range of the spectrogram picture, in dB. */
  dynamicRange: number;
  tiers: AnnotationTier[];
  /** The tiers that follow the line of text, by their names. */
  words: WordTiers | null;
  /** Width of the bands of the long-term average spectrum, in Hz. */
  ltasBandwidth: number;
  /** Linear prediction for the spectrum, the vocal tract and the voice source. */
  lpc: LpcSettings;
  /** The pitch analysis for editing; Praat's Manipulation uses raw autocorrelation from 75 to 600 Hz. */
  manipulation: PitchSettings;
  /** null until pitch is first edited. */
  pitchPoints: TierPoint[] | null;
  durationPoints: TierPoint[];
  formantEdit: FormantEdit | null;
}

/** As `EditSource`, with the key of the audio in the browser's storage in place of its number in the engine. */
export interface SoundSource {
  /** Another recording than the one that was opened. */
  audio?: string;
  /** Of a file. */
  name?: string;
  /** For a copied stretch. */
  copied?: { steps: EditStep[]; from: number; to: number };
  convert?: boolean;
}
export type SoundSources = Record<string, SoundSource>;

/** The points belong to one analysis, so its settings are kept with them. */
export interface FormantEdit {
  settings: FormantSettings;
  /** F1, F2, ...; null for those that are as analysed. */
  lines: (TierPoint[] | null)[];
}

export interface WordTiers {
  words: string;
  phones: string;
  /** Labels that the speech-to-text was not sure of, each with a time inside it. Another text there, and it no longer counts. */
  unsure?: { text: string; time: number }[];
}

export const DYNAMIC_RANGE = 70;

/** Praat 7 starts with filtered autocorrelation. */
const FIRST_METHOD: PitchMethod = "filteredAc";

export function newDoc(defaults: DefaultSettings): Doc {
  return {
    sound: [],
    channel: null,
    sources: {},
    pitchEdits: null,
    pulseEdits: null,
    settings: { ...defaults, pitch: defaults.pitch[FIRST_METHOD] },
    speakerChosen: false,
    picture: "spectrogram",
    auditory: { ...defaults.auditory, mfcc: defaults.mfcc },
    more: defaults.more,
    ltasOf: "all",
    dynamicRange: DYNAMIC_RANGE,
    tiers: [],
    words: null,
    ltasBandwidth: defaults.ltasBandwidth,
    lpc: defaults.lpc,
    manipulation: defaults.pitch.rawAc,
    pitchPoints: null,
    durationPoints: [],
    formantEdit: null,
  };
}

/** The analysis whose formants are edited. */
export const editedFormants = (d: Doc): FormantSettings => d.formantEdit?.settings ?? praatFormants(d.settings.formant);

/** The same settings without one of them; always the same object for the same settings, so that nothing is analysed again. */
const without = (key: "audapter" | "tracking") => {
  const made = new WeakMap<FormantSettings, FormantSettings>();
  return (f: FormantSettings): FormantSettings => {
    if (!f[key]) return f;
    let settings = made.get(f);
    if (!settings) made.set(f, (settings = { ...f, [key]: null }));
    return settings;
  };
};
/** With Praat's method. */
export const praatFormants = without("audapter");
/** As found: numbered from low to high in each frame. */
export const untracked = without("tracking");

/** The settings of `more` with the one bandwidth that there is for long-term averages. */
export const moreSettings = ({ more, ltasBandwidth, ltasOf }: Pick<Doc, "more" | "ltasBandwidth" | "ltasOf">): MoreSettings => ({
  ...more,
  ltas: { ...more.ltas, bandwidth: ltasBandwidth, voiced: ltasOf === "voice" },
  voicedLtas: { ...more.voicedLtas, bandwidth: ltasBandwidth },
});

/** Saved work, with standard values for settings that did not exist yet when it was saved. */
export function complete(saved: Doc, fresh: Doc): Doc {
  const settings = Object.fromEntries(
    Object.entries(fresh.settings).map(([k, v]) => [k, { ...v, ...saved.settings[k as keyof Settings] }]),
  ) as unknown as Settings;
  // The fit method was first a check box, which chose between two of the four.
  const { robustFit, ...cpps } = settings.cpps as Settings["cpps"] & { robustFit?: boolean };
  if (robustFit !== undefined) settings.cpps = { ...cpps, fit: robustFit ? "robustSlow" : "leastSquares" };
  // An experiment for one visit: a recording never comes back with it.
  settings.formant = praatFormants(settings.formant);
  return { ...fresh, ...saved, settings };
}

export type Speaker = "male" | "female" | "child";
export const SPEAKERS: { id: Speaker; label: string; ceiling: number }[] = [
  { id: "male", label: "Adult male", ceiling: 5000 },
  { id: "female", label: "Adult female", ceiling: 5500 },
  { id: "child", label: "Child", ceiling: 8000 },
];

/** A fixed ceiling, or the middle one of an automatic choice. Those that were chosen by hand were relative to the old one. */
export const withCeiling = (doc: Doc, ceiling: number): Doc => ({
  ...withSetting(withoutCeilingChoices(doc), "formant", { ceiling }),
  lpc: { ...doc.lpc, maxFrequency: ceiling },
});

export const withSpeaker = (doc: Doc, speaker: Speaker): Doc => ({
  ...withSetting(withCeiling(doc, ceilingOf(speaker)), "formant", { automaticCeiling: null }),
  speakerChosen: true,
});

/** The ceiling is chosen for each moment, around the one that is set; what was chosen by hand stays. */
export const withAutomaticCeiling = (doc: Doc, standard: AutomaticCeiling): Doc => ({
  ...withSetting(doc, "formant", { automaticCeiling: { ...standard, choices: doc.settings.formant.automaticCeiling?.choices ?? [] } }),
  speakerChosen: true,
});

/** Another ceiling for one stretch only. */
export const withCeilingChoice = (doc: Doc, choice: CeilingChoice, standard: AutomaticCeiling): Doc => {
  const automatic = doc.settings.formant.automaticCeiling ?? { ...standard, finder: null };
  // Those inside the new stretch no longer count.
  const kept = automatic.choices.filter((c) => c.from < choice.from || c.to > choice.to);
  return withSetting(doc, "formant", { automaticCeiling: { ...automatic, choices: [...kept, choice] } });
};

export const withoutCeilingChoices = (doc: Doc): Doc => {
  const { automaticCeiling } = doc.settings.formant;
  return automaticCeiling ? withSetting(doc, "formant", { automaticCeiling: automaticCeiling.finder ? { ...automaticCeiling, choices: [] } : null }) : doc;
};

export const isAutomatic = (f: FormantSettings): boolean => !!f.automaticCeiling?.finder;

/** The highest ceiling that an analysis with these settings can use. */
export const highestCeiling = ({ ceiling, automaticCeiling: a }: FormantSettings): number => (a ? ceiling * Math.exp(a.step * a.steps) : ceiling);

/** Below this median pitch, in Hz, a voice is hardly that of a woman or child. */
const LOW_VOICE = 140;
/** Whether to ask about the speaker: a low voice, and settings for a woman that nobody chose. */
export const asksForMale = (doc: Doc, medianPitch: number | null): boolean =>
  medianPitch !== null && medianPitch < LOW_VOICE && !doc.speakerChosen && !isAutomatic(doc.settings.formant) && speakerFor(doc.settings.formant.ceiling) === "female";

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
