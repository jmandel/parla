// The steps on the sound in words, for the list of steps and for notices.
import type { EditStep, SoundFilter } from "../engine/types";
import { plain } from "../format";

const time = (t: number) => plain(Number(t.toFixed(3)));
const stretch = ({ from, to }: { from: number; to: number }) => `${time(from)}–${time(to)} s`;
const hz = (from: number, to: number) => (to ? `${plain(from)}–${plain(to)} Hz` : `from ${plain(from)} Hz`);

function filtered(f: SoundFilter): string {
  switch (f.kind) {
    case "passBand": return `Pass ${hz(f.from, f.to)}`;
    case "stopBand": return `Stop ${hz(f.from, f.to)}`;
    case "oneFormant": return `Filter with a formant at ${plain(f.frequency)} Hz`;
    case "preEmphasis": return `Pre-emphasis from ${plain(f.from)} Hz`;
    case "deEmphasis": return `De-emphasis from ${plain(f.from)} Hz`;
  }
}

/** `name` gives the name of a source, when it is another recording. */
export function inWords(step: EditStep, name: (source: string) => string | null = () => null): string {
  const of = (source: string) => {
    const n = name(source);
    return n ? ` “${n}”` : "";
  };
  switch (step.kind) {
    case "cut": return `Cut ${stretch(step)}`;
    case "keep": return `Keep only ${stretch(step)}`;
    case "paste": return `Paste${of(step.source)} ${step.from === step.to ? `at ${time(step.from)} s` : `over ${stretch(step)}`}`;
    case "insertSilence": return `Insert ${time(step.duration)} s of silence at ${time(step.at)} s`;
    case "silence": return `Silence ${stretch(step)}`;
    case "reverse": return `Reverse ${stretch(step)}`;
    case "fadeIn": return `Fade in ${stretch(step)}`;
    case "fadeOut": return `Fade out ${stretch(step)}`;
    case "level": return `Level ${step.dB > 0 ? "+" : ""}${plain(step.dB)} dB, ${stretch(step)}`;
    case "multiply": return `Multiply by ${plain(step.factor)}, ${stretch(step)}`;
    case "filter": return `${filtered(step.filter)}, ${stretch(step)}`;
    case "reduceNoise": return `Reduce noise, ${stretch(step)}`;
    case "scalePeak": return `Scale peak to ${plain(step.peak)}`;
    case "scaleIntensity": return `Scale intensity to ${plain(step.dB)} dB`;
    case "subtractMean": return "Subtract mean";
    case "resample": return `Resample to ${plain(step.sampleRate)} Hz`;
    case "lengthen": return `Lengthen by ${plain(step.factor)}`;
    case "append": return `${step.at === "end" ? "Append" : "Put before"}${of(step.source)}`;
    case "extractChannel": return `Keep channel ${step.channel + 1}`;
    case "mono": return "Convert to mono";
    case "manipulation": return step.duration.length ? "Change pitch and duration" : "Change pitch";
    case "formants": return "Move formants";
    case "addChannels": return `Add channels of${of(step.source) || " a recording"}`;
  }
}
