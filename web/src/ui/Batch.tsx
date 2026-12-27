import { useEffect, useMemo } from "react";
import { addFiles, batch, changeSettings, prepare, removeAll, removeFile, setTier, tierNames, useBatch } from "../batch";
import { COLUMN_GROUPS, type ColumnGroup, columnsFor, measurementsCsv } from "../export/columns";
import { fixed } from "../format";
import { store, useApp } from "../store";
import { PitchUnitSelect } from "./Measurements";
import { Button, Field } from "./controls";
import { AUDIO, GRID, attempt, pick, save } from "./files";
import { Icon } from "./icons";
import { SettingsList } from "./Settings";

const choose = () => pick(`${AUDIO},${GRID}`, true, (f) => void addFiles(f));
/** More rows than this make the page slow; the CSV file has all of them. */
const SHOWN = 1000;

export const saveBatch = () =>
  attempt(() => {
    const { files, groups } = batch.get();
    save(measurementsCsv(files.flatMap((f) => f.parts ?? []), groups, store.get().unit), "text/csv;charset=utf-8", "measurements.csv");
  });

export function BatchView({ narrow }: { narrow: boolean }) {
  const files = useBatch((s) => s.files);
  const groups = useBatch((s) => s.groups);
  const tier = useBatch((s) => s.tier);
  const unmatched = useBatch((s) => s.unmatched);
  const running = useBatch((s) => s.running);
  const defaults = useApp((s) => s.defaults);
  useEffect(prepare, [defaults]);

  const unit = useApp((s) => s.unit);
  const columns = useMemo(() => columnsFor(groups, unit, tier !== null).filter((c) => !c.file), [groups, unit, tier]);
  const rows = useMemo(
    () => files.flatMap((f) => (f.parts ?? [null]).map((part, i) => ({ f, part, first: i === 0 }))),
    [files],
  );
  const done = files.filter((f) => f.parts).length;
  const labelled = tier !== null;

  return (
    <div className="batch">
      <div className="bar">
        <Button label="Add files" primary={!files.length} onClick={choose} />
        {!narrow && <Button label="Export CSV" disabled={!files.length || running} onClick={saveBatch} />}
        {!narrow && <Button label="Remove all" disabled={!files.length} onClick={removeAll} />}
        <span className="status" role="status">{running ? `${done} of ${files.length} measured` : ""}</span>
      </div>
      {unmatched.length > 0 && (
        <p className="problem">
          No recording with the same name: {unmatched.map((g) => g.name).join(", ")}
        </p>
      )}
      {files.length === 0 ? (
        <p className="empty-line">Add recordings, and TextGrids with the same names to measure labelled intervals.</p>
      ) : (
        <div className="table-scroll" tabIndex={0} role="region" aria-label="Measurements">
          <table>
            <thead>
              <tr>
                <th scope="col">File</th>
                {labelled && <th scope="col">Label</th>}
                <th scope="col" className="n">Start <span className="unit">s</span></th>
                <th scope="col" className="n">Duration <span className="unit">s</span></th>
                {columns.map((c) => (
                  <th key={c.id} scope="col" className="n">{c.label} {c.unit && <span className="unit">{c.unit}</span>}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.slice(0, SHOWN).map(({ f, part, first }, i) => (
                <tr key={`${f.id} ${i}`} className={first ? "first" : undefined}>
                  <th scope="row">
                    <span className="file">
                      {first && (
                        <button type="button" className="bare" aria-label={`Remove ${f.file.name}`} title="Remove" onClick={() => removeFile(f.id)}>
                          <Icon name="close" />
                        </button>
                      )}
                      <span className="text">{f.file.name}</span>
                    </span>
                  </th>
                  {part?.measurements ? (
                    <>
                      {labelled && <td>{part.label}</td>}
                      <td className="n">{fixed(part.from, 3)}</td>
                      <td className="n">{fixed(part.to - part.from, 3)}</td>
                      {columns.map((c) => (
                        <td key={c.id} className="n">{c.show(c.value(part.measurements!))}</td>
                      ))}
                    </>
                  ) : (
                    <td colSpan={columns.length + 2 + Number(labelled)} className={part ? "problem" : "waiting"}>
                      {part ? part.problem : "Waiting"}
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
          {rows.length > SHOWN && <p>The first {SHOWN} of {rows.length} rows are shown. The CSV file has all of them.</p>}
        </div>
      )}
    </div>
  );
}

export function BatchPanel() {
  const files = useBatch((s) => s.files);
  const groups = useBatch((s) => s.groups);
  const tier = useBatch((s) => s.tier);
  const doc = useBatch((s) => s.doc);
  const names = useMemo(() => tierNames(files), [files]);
  const toggle = (g: ColumnGroup) => {
    const next = new Set(groups);
    if (!next.delete(g)) next.add(g);
    batch.set({ groups: next });
  };
  return (
    <>
      <div className="measurements">
        <section>
          <h2>Measure</h2>
          <Field label="Part">
            {(id) => (
              <select id={id} value={tier === null ? "" : `t${tier}`} onChange={(e) => setTier(e.target.value ? e.target.value.slice(1) : null)}>
                <option value="">Whole files</option>
                {names.map((n) => (
                  <option key={n} value={`t${n}`}>Tier {n}</option>
                ))}
              </select>
            )}
          </Field>
          <Field label="Pitch unit">{(id) => <PitchUnitSelect id={id} />}</Field>
          {COLUMN_GROUPS.map((g) => (
            <Field key={g.id} label={g.label}>
              {(id) => <input id={id} type="checkbox" checked={groups.has(g.id)} onChange={() => toggle(g.id)} />}
            </Field>
          ))}
        </section>
      </div>
      {doc && <SettingsList doc={doc} change={changeSettings} finish={() => {}} picture={false} speaker />}
    </>
  );
}
