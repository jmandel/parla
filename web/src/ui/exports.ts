// The Export menu of each mode.
import { notify, result, voiceSource } from "../actions";
import { combined } from "../draw/canvas";
import { moreSettings } from "../doc/doc";
import { engine } from "../engine-instance";
import { COLUMN_GROUPS, measurementsCsv } from "../export/columns";
import { mapLabels, toCodes } from "../labels/codes";
import { praatScript } from "../export/praatScript";
import { auditoryCsv, formantCsv, intensityCsv, mfccCsv, pitchCsv, spectrumCsv, tractCsv } from "../export/tracks";
import { type State, store } from "../store";
import { measuring } from "../sound/corrections";
import { fit } from "../sound/fit";
import type { Range } from "../view/timeline";
import type { MenuGroup } from "./controls";
import { attempt, save } from "./files";

const CSV = "text/csv;charset=utf-8";
const ALL = new Set(COLUMN_GROUPS.map((g) => g.id));
/** What the panel shows without being asked for more. */
const FIRST = new Set([...ALL].filter((g) => g !== "spectrum"));

export const stem = (name: string) => name.replace(/\.[^.]+$/, "") || "recording";

function base(s: State): string {
  const r = s.selection;
  const name = stem(s.recording!.name);
  return r && r.to > r.from ? `${name} ${r.from.toFixed(3)}-${r.to.toFixed(3)}` : name;
}
const part = (s: State): Range | null => (s.selection && s.selection.to > s.selection.from ? s.selection : null);

async function saveWav(id: number, r: Range, name: string): Promise<void> {
  const { bytes, clipped } = await engine.encodeWav(id, r.from, r.to);
  save(bytes as Uint8Array<ArrayBuffer>, "audio/wav", name);
  if (clipped) notify(`${clipped} samples were louder than a WAV file can hold and were clipped.`);
}

const measurements = () =>
  attempt(async () => {
    const s = store.get();
    const { info, name } = s.recording!;
    const { from, to } = s.selection ?? { from: 0, to: info.duration };
    const { id } = s.recording!.analysed;
    const m = await engine.measure(id, await measuring(fit, id, s.history!.present), from, to, "export");
    // Bands and the glottal-to-noise excitation ratio, if somebody looks at such values.
    const further = s.moreSpectrum || !!s.gne.value;
    const more = further ? await engine.measureMore(id, moreSettings(s.history!.present), from, to, ["spectrum", "ltas", ...(s.gne.value ? ["gne" as const] : [])], "export") : null;
    save(measurementsCsv([{ file: name, from: m.from, to: m.to, measurements: m, more }], further ? ALL : FIRST, s.unit), CSV, `${base(s)} measurements.csv`);
  });

const picture = () =>
  attempt(async () => {
    const s = store.get();
    const canvases = document.querySelectorAll<HTMLCanvasElement>(".stage .track:not(.overview .track) canvas");
    const style = getComputedStyle(document.documentElement);
    const ratio = Math.max(2, devicePixelRatio);
    const size = parseFloat(style.fontSize) * 0.75 * ratio;
    const image = combined(canvases, style.getPropertyValue("--bg"), style.getPropertyValue("--ink"), `${size}px system-ui, sans-serif`, ratio);
    const blob = await new Promise<Blob | null>((done) => image.toBlob(done, "image/png"));
    if (!blob) throw new Error("The browser could not make the picture.");
    save(blob, "image/png", `${stem(s.recording!.name)} ${s.view.from.toFixed(3)}-${s.view.to.toFixed(3)}.png`);
  });

/** `codes`: symbols as Praat's backslash codes, for scripts that expect them. */
export const saveTextGrid = (codes = false) =>
  attempt(async () => {
    const { recording, history } = store.get();
    const { tiers } = history!.present;
    if (!tiers.length) throw new Error("There are no annotation tiers to save.");
    const text = await engine.writeTextGrid({ xmin: 0, xmax: recording!.info.duration, tiers: codes ? mapLabels(tiers, toCodes).tiers : tiers });
    save(text, "text/plain;charset=utf-8", `${stem(recording!.name)}.TextGrid`);
  });

export const saveResult = () =>
  attempt(async () => {
    const info = await result();
    await saveWav(info.id, { from: 0, to: info.duration }, `${stem(store.get().recording!.name)} edited.wav`);
  });

export const saveSource = () =>
  attempt(async () => {
    const { id, duration } = await voiceSource();
    const s = store.get();
    await saveWav(id, part(s) ?? { from: 0, to: duration }, `${base(s)} voice source.wav`);
  });

const PICTURE_NAMES = { spectrogram: "", bark: "Bark spectrogram", mel: "Mel spectrogram", cochleagram: "Cochleagram", mfcc: "MFCC" };

/** The picture in the place of the spectrogram as numbers, one row for each frame. */
const pictureNumbers = () =>
  attempt(async () => {
    const s = store.get();
    const { picture, auditory } = s.history!.present;
    if (picture === "spectrogram") return;
    const { id, duration } = s.recording!.analysed;
    const r = part(s) ?? { from: 0, to: duration };
    const text = picture === "mfcc" ? mfccCsv(await engine.mfcc(id, auditory.mfcc, "export"), r) : auditoryCsv(await engine.auditorySpectrogram(id, auditory[picture], r.from, r.to, "export"));
    save(text, CSV, `${base(s)} ${PICTURE_NAMES[picture].toLowerCase()}.csv`);
  });

/** The corrected contour with all candidates, for Praat and for the exported script. */
const pitchFile = () =>
  attempt(async () => {
    const { recording, history } = store.get();
    const d = history!.present;
    const { id } = recording!.analysed;
    const text = await engine.writePitch(id, d.settings.pitch, (await fit.pitch(id, d))?.edits ?? null);
    save(text, "text/plain;charset=utf-8", `${stem(recording!.name)}.Pitch`);
  });

export function exportGroups(s: State): MenuGroup[] {
  const r = part(s);
  const name = s.recording!.name;
  const track = (label: string, on: boolean, make: () => string | null, file: string) =>
    on ? [{ label, onSelect: () => attempt(() => {
      const text = make();
      if (text) save(text, CSV, `${base(s)} ${file}.csv`);
    }) }] : [];
  return [
    {
      heading: r ? `Export selection ${r.from.toFixed(3)}–${r.to.toFixed(3)} s` : "Export whole recording",
      items: [
        ...(s.selection && !r ? [] : [{ label: "Measurements (CSV)", onSelect: measurements }]),
        ...track("Pitch track (CSV)", s.layers.pitch && !!s.pitch.value, () => s.pitch.value && pitchCsv(s.pitch.value, r), "pitch"),
        ...(s.history!.present.pitchEdits ? [{ label: "Corrected pitch for Praat (Pitch)", onSelect: pitchFile }] : []),
        ...track("Formant tracks (CSV)", !!s.formants.value && !s.formants.value.refused, () => s.formants.value && formantCsv(s.formants.value, r), "formants"),
        ...track("Intensity track (CSV)", !!s.intensity.value, () => s.intensity.value && intensityCsv(s.intensity.value, r), "intensity"),
        ...(s.history!.present.picture !== "spectrogram" ? [{ label: `${PICTURE_NAMES[s.history!.present.picture]} (CSV)`, onSelect: pictureNumbers }] : []),
        ...track("Spectrum (CSV)", !!s.spectrum.value, () => s.spectrum.value && spectrumCsv(s.spectrum.value), "spectrum"),
        ...track("Long-term average spectrum (CSV)", !!s.ltas.value, () => s.ltas.value && spectrumCsv(s.ltas.value), "ltas"),
        ...track("Linear prediction (CSV)", !!s.tract.value, () => s.tract.value && spectrumCsv(s.tract.value.spectrum), "linear prediction"),
        ...track("Vocal tract (CSV)", !!s.tract.value, () => s.tract.value && tractCsv(s.tract.value), "vocal tract"),
        { label: "Sound (WAV)", onSelect: () => attempt(() => saveWav(s.recording!.info.id, r ?? { from: 0, to: s.recording!.info.duration }, `${base(s)}.wav`)) },
        {
          label: "Praat script",
          onSelect: () => attempt(() => {
            const { settings, ltasBandwidth, pitchEdits, pulseEdits } = s.history!.present;
            const ltas = s.spectrumOpen && s.spectrumType === "average" ? ltasBandwidth : null;
            const corrected = { pitch: pitchEdits ? `${stem(name)}.Pitch` : null, pulses: pulseEdits !== null };
            save(praatScript(name, settings, s.defaults!.pitch.rawCc, s.selection, ltas, corrected, s.moreSpectrum || s.gne.value ? moreSettings(s.history!.present) : null), "text/plain;charset=utf-8", `${stem(name)}.praat`);
          }),
        },
      ],
    },
    {
      heading: "Export view",
      items: [
        { label: "Picture (PNG)", onSelect: picture },
      ],
    },
    {
      heading: "Export annotation",
      items: [
        { label: "TextGrid", detail: "Ctrl S", disabled: !s.history!.present.tiers.length, onSelect: () => saveTextGrid() },
        ...(mapLabels(s.history!.present.tiers, toCodes).changed ? [{ label: "TextGrid with Praat’s codes for symbols", onSelect: () => saveTextGrid(true) }] : []),
      ],
    },
  ];
}
