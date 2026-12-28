// The bundled recordings, described in samples/index.json. A link ending in #sample=<id> opens one; with &edit,
// &formants, &prediction or &vowels, in that place.
import { report, showSample } from "./actions";
import { addFiles, changeSettings } from "./batch";
import { type Doc, withSetting, withSpeaker } from "./doc/doc";
import { fitTiers } from "./doc/tiers";
import { engine } from "./engine-instance";
import type { TextGrid } from "./engine/types";
import { type SampleEntry, store } from "./store";

const FOLDER = "./samples/";
const SPEAKERS = { adultMale: "male", adultFemale: "female", child: "child" } as const;

async function get(path: string): Promise<Response> {
  const r = await fetch(FOLDER + path).catch(() => null);
  if (!r?.ok) throw new Error("The sample could not be loaded. Check the connection.");
  return r;
}

let list: Promise<SampleEntry[]> | null = null;
export function loadSamples(): Promise<SampleEntry[]> {
  list ??= get("index.json").then((r) => r.json() as Promise<SampleEntry[]>);
  list.catch(() => (list = null));
  return list;
}

/** The settings that suit the voice, set where the user sees them. */
function suited(d: Doc, { speaker, pitchFloor }: SampleEntry): Doc {
  let doc = withSpeaker(d, SPEAKERS[speaker]);
  if (pitchFloor) {
    doc = withSetting(withSetting(doc, "pitch", { floor: pitchFloor }), "voice", { floor: pitchFloor });
    doc = { ...doc, manipulation: { ...doc.manipulation, floor: pitchFloor } };
  }
  return doc;
}

const fetchFile = async (path: string) => new File([await (await get(path)).arrayBuffer()], path.split("/").at(-1)!);

async function find(id: string): Promise<SampleEntry> {
  const sample = (await loadSamples()).find((s) => s.id === id);
  if (!sample) throw new Error(`There is no sample "${id}".`);
  return sample;
}

/** The recordings of a sample of several files, with their labels, for showing without opening them. */
export async function labelledSample(id: string): Promise<{ title: string; files: { file: File; grid: TextGrid }[] }> {
  const { title, files = [] } = await find(id);
  return {
    title,
    files: await Promise.all(files.map(async (f) => {
      const [file, grid] = await Promise.all([fetchFile(f.file), fetchFile(f.textGrid)]);
      return { file, grid: await engine.parseTextGrid(await grid.arrayBuffer()) };
    })),
  };
}

const PLACES = {
  edit: { mode: "edit", editing: "pitch" },
  formants: { mode: "edit", editing: "formants" },
  prediction: { mode: "analyze", spectrumOpen: true, spectrumType: "prediction" },
  pitch: { mode: "analyze", correcting: "pitch" },
  sound: { mode: "edit", editing: "sound" },
  vowels: { mode: "vowels" },
  audapter: { mode: "analyze" },
} as const;
type Place = keyof typeof PLACES;

/** `place`: where it opens, if not where such a sample belongs. */
export async function openSample(id: string, place?: Place): Promise<void> {
  try {
    store.set({ busy: "Opening the sample…", error: null });
    const sample = await find(id);
    if (sample.files) {
      history.replaceState(null, "", `#sample=${id}${place ? `&${place}` : ""}`);
      // Vowels shows it without opening anything.
      if (place === "vowels") return store.set({ ...PLACES[place], busy: null });
      const files = await Promise.all(sample.files.flatMap((f) => [fetchFile(f.file), fetchFile(f.textGrid)]));
      store.set({ mode: "batch", busy: null });
      changeSettings((d) => suited(d, sample));
      await addFiles(files, sample.tier ?? null);
      return;
    }
    const [audio, grid] = await Promise.all([
      fetchFile(sample.file!),
      sample.textGrid ? fetchFile(sample.textGrid).then(async (f) => engine.parseTextGrid(await f.arrayBuffer())) : null,
    ]);
    const standard = store.get().defaults?.audapter;
    await showSample(sample, audio, (d, duration) => {
      const doc = { ...suited(d, sample), tiers: grid ? fitTiers(grid, duration).tiers : [] };
      return place === "audapter" && standard ? withSetting(doc, "formant", { audapter: standard }) : doc;
    });
    if (place) store.set(PLACES[place]);
  } catch (e) {
    report(e);
  }
}

const LINK = /^#sample=([\w-]+)(?:&(edit|formants|prediction|vowels|pitch|sound|audapter))?$/;
/** The sample named in the address, if any, and the place to open it in. */
export const linkedSample = (): string | null => LINK.exec(location.hash)?.[1] ?? null;
export const linkedPlace = (): Place | undefined => LINK.exec(location.hash)?.[2] as Place | undefined;
