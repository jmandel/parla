// The bundled recordings, described in samples/index.json. A link ending in #sample=<id> opens one; #sample=<id>&edit, for
// changing its pitch and duration.
import { report, showSample } from "./actions";
import { addFiles, changeSettings } from "./batch";
import { type Doc, withSetting, withSpeaker } from "./doc/doc";
import { fitTiers } from "./doc/tiers";
import { engine } from "./engine-instance";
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

export async function openSample(id: string, edit = false): Promise<void> {
  try {
    store.set({ busy: "Opening the sample…", error: null });
    const sample = (await loadSamples()).find((s) => s.id === id);
    if (!sample) throw new Error(`There is no sample "${id}".`);
    const file = async (path: string) => new File([await (await get(path)).arrayBuffer()], path.split("/").at(-1)!);
    if (sample.files) {
      const files = await Promise.all(sample.files.flatMap((f) => [file(f.file), file(f.textGrid)]));
      store.set({ mode: "batch", busy: null });
      history.replaceState(null, "", `#sample=${id}`);
      changeSettings((d) => suited(d, sample));
      await addFiles(files, sample.tier ?? null);
      return;
    }
    const [audio, grid] = await Promise.all([
      file(sample.file!),
      sample.textGrid ? file(sample.textGrid).then(async (f) => engine.parseTextGrid(await f.arrayBuffer())) : null,
    ]);
    await showSample(sample, audio, (d, duration) => ({ ...suited(d, sample), tiers: grid ? fitTiers(grid, duration).tiers : [] }));
    if (edit) store.set({ mode: "edit" });
  } catch (e) {
    report(e);
  }
}

/** The sample named in the address, if any. */
export const linkedSample = (): string | null => /^#sample=([\w-]+)(&edit)?$/.exec(location.hash)?.[1] ?? null;
export const linkedToEdit = (): boolean => location.hash.endsWith("&edit");
