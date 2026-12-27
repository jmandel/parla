// Corrections of pitch and pulses by hand. The document keeps them as they were made, with their times. What fits the
// analysis of the sound and the settings of the moment is derived from that, so that other settings lose nothing.
import type { Doc } from "../doc/doc";
import type {
  EditStep, Engine, MeasureSettings, PitchCorrection, PitchEdits, PitchSettings, PulseEdits, TimeChange, VoiceSettings,
} from "../engine/types";

type Fitter = Pick<Engine, "fitPitchEdits" | "fitPulseEdits">;

export interface Fit<E, L> {
  edits: E;
  lost: L[];
}

/** The last results, by what they were made of. */
function remembered<A extends unknown[], R>(make: (...a: A) => Promise<R>): (...a: A) => Promise<R> {
  const known: { a: A; result: Promise<R> }[] = [];
  return (...a) => {
    const old = known.find((k) => k.a.every((x, i) => x === a[i]));
    if (old) return old.result;
    const result = make(...a);
    known.unshift({ a, result });
    known.length = Math.min(known.length, 4);
    result.catch(() => {
      const i = known.findIndex((k) => k.result === result);
      if (i >= 0) known.splice(i, 1);
    });
    return result;
  };
}

export function fitting(engine: Fitter) {
  const pitch = remembered((id: number, settings: PitchSettings, edits: PitchEdits): Promise<Fit<PitchEdits, PitchCorrection>> => engine.fitPitchEdits(id, settings, edits));
  const pulses = remembered((id: number, settings: VoiceSettings, edits: PulseEdits): Promise<Fit<PulseEdits, number>> => engine.fitPulseEdits(id, settings, edits));
  return {
    pitch: (id: number, d: Doc) => (d.pitchEdits ? pitch(id, d.settings.pitch, d.pitchEdits) : Promise.resolve(null)),
    pulses: (id: number, d: Doc) => (d.pulseEdits ? pulses(id, d.settings.voice, d.pulseEdits) : Promise.resolve(null)),
  };
}

/** For `measure`: the settings with the corrections that fit. */
export async function measuring(fit: ReturnType<typeof fitting>, id: number, d: Doc): Promise<MeasureSettings> {
  const [pitch, pulses] = await Promise.all([fit.pitch(id, d), fit.pulses(id, d)]);
  return { ...d.settings, pitchEdits: pitch?.edits ?? null, pulseEdits: pulses?.edits ?? null };
}

/** The edits after a change, with those that did not fit the analysis kept beside them, unless the change was at their place. */
export function withLost(edits: PitchEdits, lost: PitchCorrection[]): PitchEdits | null {
  const apart = lost.filter((l) => !edits.corrections.some((c) => c.from < l.to && c.to > l.from));
  const corrections = [...edits.corrections, ...apart].sort((a, b) => a.from - b.from);
  return corrections.length || edits.steps.length ? { ...edits, corrections } : null;
}

/** Steps that keep the times but not what sounds there. */
const replacing = (step: EditStep) => step.kind === "silence" || step.kind === "reverse";

/** The corrections after a step on the sound: with new times, and without those whose sound is gone. */
export async function moveCorrections(engine: Pick<Engine, "followTimes">, doc: Doc, step: EditStep, changes: TimeChange[]): Promise<Doc> {
  const { pitchEdits, pulseEdits } = doc;
  if (!pitchEdits && !pulseEdits) return doc;
  const gone = (t: number) => replacing(step) && "from" in step && t >= step.from && t <= step.to;
  const moved = async (times: number[]) => (changes.length && times.length ? [...(await engine.followTimes(Float64Array.from(times), changes))] : times);
  const [pitch, removed, added] = await Promise.all([
    moved((pitchEdits?.corrections ?? []).flatMap((c) => [c.from, c.to, (c.from + c.to) / 2])),
    moved(pulseEdits?.removed ?? []),
    moved(pulseEdits?.added ?? []),
  ]);
  const corrections = (pitchEdits?.corrections ?? []).flatMap((c, i): PitchCorrection[] => {
    const [from, to, middle] = pitch.slice(3 * i, 3 * i + 3) as [number, number, number];
    if (Number.isNaN(middle) || gone(middle)) return [];
    // A frame that a cut went through is as long as before, around what is left of it.
    const half = (c.to - c.from) / 2;
    return [{ ...c, from: Number.isNaN(from) ? middle - half : from, to: Number.isNaN(to) ? middle + half : to }];
  });
  const left = (times: number[]) => times.filter((t) => !Number.isNaN(t) && !gone(t));
  const pulses = { removed: left(removed), added: left(added) };
  return {
    ...doc,
    pitchEdits: pitchEdits && (corrections.length || pitchEdits.steps.length) ? { ...pitchEdits, corrections } : null,
    pulseEdits: pulses.removed.length || pulses.added.length ? pulses : null,
  };
}
