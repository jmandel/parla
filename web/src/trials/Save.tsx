// What will be written, and where. Originals are never touched.
import { useEffect, useMemo, useState } from "react";
import { canWrite, resultsName, type Written } from "../files";
import { save as download } from "../ui/files";
import { Button } from "../ui/controls";
import type { LogEntry, Planted } from "./engine/types";
import { useKeys } from "./keys";
import { compare } from "./model";
import { infoOf, note, openTrials, report, saveCopy, store, theEngine, useSettings, useTrials, wholeLog } from "./session";

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

type Saved = { zip: string } | { folder: string; result: Written };

export function Save() {
  const session = useTrials((s) => s.session)!;
  const opened = useTrials((s) => s.opened)!;
  const home = useTrials((s) => s.home);
  const place = home.split("/").at(-1) || opened.folder.name;
  const review = useTrials((s) => s.review);
  const heard = useTrials((s) => s.heard.size);
  const accepted = useTrials((s) => s.history!.present.accepted);
  const progress = useTrials((s) => s.progress);
  const settings = useSettings();
  const [saved, setSaved] = useState<Saved | null>(null);
  const [writing, setWriting] = useState<number | null>(null);
  useEffect(() => setSaved(null), [settings]);

  const open = useMemo(() => openTrials(store.get()).length, [review, settings]);
  const bad = Object.values(settings.trials).filter((t) => t.bad).length;
  const listenable = session.trials.filter((t) => !t.problem).length;
  const undecided = session.vowels.filter((v) => !accepted[v.vowel]).map((v) => v.vowel);
  const ready = progress.total > 0 && progress.analysed >= progress.total;
  const remains = [
    heard < listenable && `${plural(listenable - heard, "trial")} not heard`,
    undecided.length && `LPC order not accepted for ${undecided.map((v) => `${v} (${settings.vowels[v]!.nlpc} is used)`).join(", ")}`,
    open && `${plural(open, "trial")} in doubt, saved as ${open === 1 ? "it is" : "they are"}`,
  ].filter((x) => typeof x === "string");

  const run = async (work: () => Promise<Saved | null>) => {
    setWriting(0);
    setSaved(null);
    try {
      setSaved(await work());
    } catch (e) {
      report(e);
    } finally {
      setWriting(null);
    }
  };
  const log = () => wholeLog();
  const toZip = () => run(async () => {
    const name = `${session.name.replace(/[^\p{L}\p{N}._-]+/gu, "_")}-${resultsName()}.zip`;
    const bytes = await theEngine().exportZip(settings, log(), { onProgress: setWriting });
    download(bytes as Uint8Array<ArrayBuffer>, "application/zip", name);
    note(`saved the results as ${name}`);
    return { zip: name };
  });
  const toFolder = () => run(async () => {
    const files = await theEngine().export(settings, log(), { onProgress: (f) => setWriting(f / 2) });
    const result = await opened.folder.write!(files, (f) => setWriting(0.5 + f / 2), home);
    note(`saved the results in ${result.folder}${result.failed ? `, not complete: stopped at ${result.failed.path}` : ""}`);
    return { folder: home ? `${opened.folder.name}/${home}` : place, result };
  });

  const idle = writing === null && ready;
  useKeys({ Enter: () => idle && void (opened.folder.write ? toFolder() : toZip()) });
  return (
    <main className="save">
      <div className="text-page">
        <section>
          <h2>Save</h2>
          <p>
            {plural(session.trials.length, "trial")}, {bad} marked as bad.
            {remains.length > 0 && ` Still open: ${remains.join("; ")}.`}
          </p>
          <div className="buttons">
            {opened.folder.write && <Button label={`Save in the folder ${place}`} keys="Enter" primary disabled={!idle} onClick={toFolder} />}
            <Button label="Save as zip" keys={opened.folder.write ? undefined : "Enter"} primary={!opened.folder.write} disabled={!idle} onClick={toZip} />
            {!opened.folder.write && canWrite() && <Button label="Copy the session to a folder" disabled={!idle} onClick={() => void saveCopy()} />}
          </div>
          <p className="detail wrap">
            {opened.folder.write
              ? `Everything goes into a new folder, ${resultsName()}, beside the files of the session. No existing file is changed.`
              : `The zip holds the results only.${canWrite() ? " With a copy of the session on this computer, results can be written beside its files." : ""}`}
          </p>
          {!ready && <p role="status">Analysed {progress.analysed} of {progress.total} trials.</p>}
          {writing !== null && <p role="status">Writing… {Math.round(writing * 100)} %</p>}
          {saved && <Result saved={saved} />}
        </section>
        <section>
          <h2>Files</h2>
          <table className="files">
            <tbody>
              <tr><td>trials/</td><td>One file per trial with its settings and tracks, for wave_viewer</td></tr>
              <tr><td>wave_viewer_params.mat</td><td>Settings, for wave_viewer</td></tr>
              <tr><td>dataVals.mat</td><td>F1, F2 and duration of every trial, for free-speech</td></tr>
              <tr><td>trials.csv</td><td>One row per trial with its condition, for a spreadsheet or R</td></tr>
              <tr><td>decisions.json</td><td>Settings, and who decided what and when</td></tr>
              <tr><td>README.txt</td><td>What the files are</td></tr>
            </tbody>
          </table>
        </section>
        {session.simulated && <Comparison finished={ready && !open && !undecided.length} />}
        <Log entries={log()} />
      </div>
    </main>
  );
}

function Result({ saved }: { saved: Saved }) {
  if ("zip" in saved) return <p role="status">Saved as {saved.zip} in the browser's download folder.</p>;
  const { folder, written, failed } = saved.result;
  if (!failed) return <p role="status">Saved {plural(written.length, "file")} in {saved.folder}/{folder}.</p>;
  return (
    <p role="alert" className="problem">
      Not everything was saved. Writing stopped at {failed.path}: {failed.reason}. {written.length ? `Complete in ${saved.folder}/${folder}: ${plural(written.length, "file")}, up to ${written.at(-1)}.` : "Nothing was written."} Try again, or save as zip.
    </p>
  );
}

/** Only after the work: seeing it earlier would spoil the exercise. */
function Comparison({ finished }: { finished: boolean }) {
  const planted = useTrials((s) => s.planted);
  const review = useTrials((s) => s.review);
  const c = useMemo(() => (planted && review ? compare(planted, review.measurements) : null), [planted, review]);
  const show = () => void theEngine().planted().then((p) => store.set({ planted: p ?? [] }), report);
  const rows = (list: Planted[]) => list.map((p) => <tr key={p.trial}><td className="n">{p.trial}</td><td>{infoOf(p.trial)?.word}</td><td>{p.what}</td></tr>);
  return (
    <section>
      <h2>Planted errors</h2>
      {!c ? (
        <>
          <p>This session is simulated, and errors were planted in it. {finished ? "Compare them with your decisions." : "They can be compared with your decisions when every vowel has an accepted LPC order and no trial is in doubt."}</p>
          <div className="buttons"><Button label="Compare" disabled={!finished} onClick={show} /></div>
        </>
      ) : (
        <table className="files">
          <tbody>
            <tr><th colSpan={3}>Found or repaired: {c.found.length} of {c.found.length + c.missed.length}</th></tr>
            {rows(c.found)}
            <tr><th colSpan={3}>Missed: {c.missed.length}</th></tr>
            {rows(c.missed)}
            <tr><th colSpan={3}>Marked as bad without a planted reason: {c.wronglyMarked.length}</th></tr>
            {c.wronglyMarked.map((t) => <tr key={t}><td className="n">{t}</td><td>{infoOf(t)?.word}</td><td /></tr>)}
          </tbody>
        </table>
      )}
    </section>
  );
}

function Log({ entries }: { entries: LogEntry[] }) {
  const time = (iso: string) => new Date(iso).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return (
    <details className="group">
      <summary>Log <span className="detail">{plural(entries.length, "entry", "entries")}</span></summary>
      <table className="files">
        <tbody>
          {entries.toReversed().map((e, i) => (
            <tr key={i}>
              <td className="n">{time(e.time)}</td>
              <td className="who">{e.by === "person" ? "You" : "praatrs"}</td>
              <td>{e.trial !== undefined ? `Trial ${e.trial}: ` : e.vowel ? `${e.vowel}: ` : ""}{e.action}{e.suggestion && <span className="detail wrap"> {e.suggestion}</span>}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </details>
  );
}
