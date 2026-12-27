// The corrections that fit, for everything that uses the pitch contour or the pulses.
import type { Doc } from "../doc/doc";
import { engine } from "../engine-instance";
import type { PitchSettings, TierPoint } from "../engine/types";
import { fitting } from "./corrections";

export const fit = fitting(engine);

/** The analysis from which Edit takes its points: its own, or, once somebody corrected the pitch, the corrected one. */
export const contourSettings = (d: Doc): PitchSettings => (d.pitchEdits ? d.settings.pitch : d.manipulation);

export const pitchPointsOf = async (id: number, d: Doc, view?: string): Promise<TierPoint[]> =>
  engine.pitchPoints(id, contourSettings(d), null, view, (await fit.pitch(id, d))?.edits ?? null);
