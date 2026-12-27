// What a step on the sound does to everything else in the document. The engine is passed in, for tests.
import type { Doc } from "../doc/doc";
import type { EditStep, Engine, LostLabel, TextGrid, TimeChange } from "../engine/types";
import type { Range } from "../view/timeline";

export type Follower = Pick<Engine, "followEdit" | "followTimes">;

export interface Followed {
  doc: Doc;
  selection: Range | null;
  lost: LostLabel[];
}

/** The new part after a step: what was pasted or inserted, or the place of a cut. Null where time did not change. */
export function placeOf(step: EditStep, changes: TimeChange[]): Range | null {
  if (step.kind === "keep") return null;
  const c = changes.at(-1);
  return c && c.content === "new" ? { from: c.from, to: c.from + c.duration } : null;
}

/** Tiers and selection after a step. `before` and `after` are durations. */
export async function follow(
  engine: Follower,
  doc: Doc,
  step: EditStep,
  changes: TimeChange[],
  selection: Range | null,
  before: number,
  after: number,
  inserted: TextGrid | null = null,
): Promise<Followed> {
  if (!changes.length) return { doc, selection, lost: [] };
  const [{ grid, lost }, times] = await Promise.all([
    engine.followEdit({ xmin: 0, xmax: before, tiers: doc.tiers }, changes, inserted),
    engine.followTimes(Float64Array.from(selection ? [selection.from, selection.to] : []), changes),
  ]);
  const [from, to] = times;
  const moved = from !== undefined && to !== undefined && !Number.isNaN(from) && !Number.isNaN(to) ? { from, to } : null;
  const place = placeOf(step, changes) ?? moved;
  const inside = (t: number) => Math.min(Math.max(t, 0), after);
  return { doc: { ...doc, tiers: grid.tiers }, selection: place && { from: inside(place.from), to: inside(place.to) }, lost };
}

const quoted = (l: LostLabel) => `“${l.text}”`;

/**
 * "2 labels removed: “ey”, “k”." Only labels with text: an empty interval is no loss. Labels of a tier that the document
 * does not have came with what was pasted.
 */
export function lossNotice(lost: LostLabel[], tiers: string[]): string | null {
  const labelled = lost.filter((l) => l.text.trim());
  const foreign = [...new Set(labelled.filter((l) => !tiers.includes(l.tier)).map((l) => `“${l.tier}”`))];
  const said = foreign.length ? `Labels of ${foreign.join(", ")} were not pasted: there is no such tier here.` : null;
  const named = labelled.filter((l) => tiers.includes(l.tier));
  if (!named.length) return said;
  const shown = named.slice(0, 5).map(quoted).join(", ");
  const rest = named.length - 5;
  return `${named.length === 1 ? "1 label" : `${named.length} labels`} removed: ${shown}${rest > 0 ? ` and ${rest} more` : ""}.${said ? ` ${said}` : ""}`;
}
