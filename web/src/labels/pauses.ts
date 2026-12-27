// Finding pauses: a tier that follows the settings as long as its pane is open.
import { editTiers, finishGesture, report } from "../actions";
import { insertTier } from "../doc/tiers";
import { engine } from "../engine-instance";
import { type AnnotationTier, type Pauses, type SilenceSettings, type SpeechActivitySettings, SupersededError } from "../engine/types";
import { Store, store } from "../store";
import { tools } from "./actions";

export interface PauseTools {
  method: "loudness" | "noise";
  /** null until somebody changes them: the engine's standard ones. */
  silences: SilenceSettings | null;
  speech: SpeechActivitySettings | null;
  found: Pauses | null;
}
export const pauses = new Store<PauseTools>({ method: "loudness", silences: null, speech: null, found: null });

/** The tier as it was put into the document last. If somebody changed it since, it is theirs, and a new one is made. */
let made: AnnotationTier | null = null;
let latest = 0;

export async function findPauses(): Promise<void> {
  const { defaults, recording } = store.get();
  if (!defaults || !recording) return;
  const mine = ++latest;
  const { method, silences, speech } = pauses.get();
  try {
    const { id } = recording.analysed;
    const found = method === "loudness" ? await engine.silences(id, silences ?? defaults.silences) : await engine.speechActivity(id, speech ?? defaults.speechActivity);
    if (mine !== latest || store.get().recording?.analysed.id !== id || !tools.get().pauses) return;
    pauses.set({ found });
    let at = 0;
    editTiers((t) => {
      const old = made ? t.indexOf(made) : -1;
      at = old < 0 ? t.length : old;
      const taken = (name: string) => t.some((x, i) => i !== old && x.name === name);
      let name = "pauses";
      for (let n = 2; taken(name); n++) name = `pauses ${n}`;
      made = { type: "intervals", name, intervals: found.intervals };
      return old < 0 ? insertTier(t, at, made) : t.map((x, i) => (i === old ? made! : x));
    }, "pauses");
    store.set({ focus: { tier: at, item: -1, mark: null } });
  } catch (e) {
    if (mine === latest && !(e instanceof SupersededError)) report(e);
  }
}

export function openPauses(): void {
  made = null;
  finishGesture();
  pauses.set({ found: null });
  tools.set({ pauses: true });
  void findPauses();
}

export function closePauses(): void {
  tools.set({ pauses: false });
  finishGesture();
}

export function changePauses(patch: Partial<PauseTools>): void {
  pauses.set(patch);
  void findPauses();
}
