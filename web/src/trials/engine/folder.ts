// Which files of a folder belong to which session.

/** The files of one session, by what they are for. Paths are those of the folder. */
export interface SessionFiles {
  source: "data.mat" | "temp_trials" | "wav";
  experiment?: string;
  parameters?: string;
  simulation?: string;
  data?: string;
  /** By trial number. */
  recordings: Map<number, string>;
  trials: Map<number, string>;
  grids: Map<number, string>;
  tables: string[];
}

/** One file per trial, as some labs save what Audapter returns, e.g. trial-12-pert.mat. */
const TRIAL = /^trial[-_ ]?(\d{1,6})(?!\d).*\.mat$/i;
const SOUND = /\.(wav|wave|aiff?|flac|mp3|ogg|m4a)$/i;
const split = (path: string) => {
  const at = path.lastIndexOf("/");
  return { dir: at < 0 ? "" : path.slice(0, at), name: path.slice(at + 1) };
};
const natural = new Intl.Collator("en", { numeric: true }).compare;
const isPretest = (dir: string) => /(^|\/)pre[^/]*$/i.test(dir);

function byFolder(paths: readonly string[]): Map<string, string[]> {
  const folders = new Map<string, string[]>();
  for (const path of paths) {
    const { dir, name } = split(path);
    const names = folders.get(dir);
    if (names) names.push(name);
    else folders.set(dir, [name]);
  }
  return folders;
}

const inside = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

/** The folders that hold a session, the likeliest first ("" = the folder itself). */
export function findSessions(paths: readonly string[]): string[] {
  const folders = byFolder(paths);
  const found: string[] = [];
  for (const [dir, names] of folders) {
    if (names.includes("data.mat")) found.push(dir);
    else if (folders.get(inside(dir, "temp_trials"))?.some((n) => /^\d+\.mat$/.test(n))) found.push(dir);
  }
  // A crashed session can have nothing but temp_trials/.
  for (const dir of folders.keys()) {
    const at = split(dir);
    if (at.name === "temp_trials" && !found.includes(at.dir) && folders.get(dir)!.some((n) => /^\d+\.mat$/.test(n))) found.push(at.dir);
  }
  for (const [dir, names] of folders) {
    const within = found.some((f) => dir === f || dir.startsWith(f ? `${f}/` : ""));
    if (!within && names.some((n) => SOUND.test(n) || TRIAL.test(n))) found.push(dir);
  }
  return found.sort((a, b) => Number(isPretest(a)) - Number(isPretest(b)) || natural(a, b));
}

/** What to read for the session in `dir`. */
export function sessionFiles(paths: readonly string[], dir: string): SessionFiles {
  const folders = byFolder(paths);
  const names = folders.get(dir) ?? [];
  const file = (name: string) => (names.includes(name) ? inside(dir, name) : undefined);
  const numbered = (folder: string) =>
    new Map(
      (folders.get(inside(dir, folder)) ?? [])
        .filter((n) => /^\d{1,6}\.mat$/.test(n))
        .map((n): [number, string] => [Number.parseInt(n, 10), inside(inside(dir, folder), n)])
        .sort((a, b) => a[0] - b[0]),
    );
  const files: SessionFiles = {
    source: "data.mat",
    experiment: file("expt.mat"),
    parameters: file("wave_viewer_params.mat"),
    simulation: file("simulated.json"),
    data: file("data.mat"),
    recordings: new Map(),
    trials: numbered("trials"),
    grids: new Map(),
    tables: [],
  };
  if (files.data) return files;
  files.recordings = numbered("temp_trials");
  if (files.recordings.size > 0) return { ...files, source: "temp_trials" };

  const single = names.filter((n) => TRIAL.test(n)).sort(natural);
  if (single.length > 0) {
    const own = single.map((n) => Number(TRIAL.exec(n)![1]));
    const unique = own.every((n) => n > 0) && new Set(own).size === own.length;
    single.forEach((n, i) => files.recordings.set(unique ? own[i]! : i + 1, inside(dir, n)));
    return { ...files, source: "temp_trials" };
  }

  files.source = "wav";
  const sounds = names.filter((n) => SOUND.test(n)).sort(natural);
  // The number in the name, if it tells them apart; else their order.
  const numbers = sounds.map((n) => Number(/(\d{1,5})(?=\D*$)/.exec(n.replace(/\.[^.]*$/, ""))?.[1] ?? 0));
  const usable = numbers.every((n) => n > 0) && new Set(numbers).size === numbers.length;
  sounds.forEach((n, i) => {
    const number = usable ? numbers[i]! : i + 1;
    files.recordings.set(number, inside(dir, n));
    const stem = n.replace(/\.[^.]*$/, "").toLowerCase();
    const grid = names.find((g) => g.toLowerCase() === `${stem}.textgrid`);
    if (grid) files.grids.set(number, inside(dir, grid));
  });
  const tables = (d: string) => (folders.get(d) ?? []).filter((n) => /\.(csv|tsv|txt)$/i.test(n)).map((n) => inside(d, n));
  files.tables = tables(dir);
  if (files.tables.length === 0 && dir) files.tables = tables(split(dir).dir);
  return files;
}

/** A name to show for a session: the participant's folder rather than "perturbed" or the like, if there is one. */
export function sessionName(folder: string, dir: string, participant: string | null): string {
  return participant || dir.split("/").filter(Boolean)[0] || folder;
}
