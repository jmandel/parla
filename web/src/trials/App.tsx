import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useSize } from "../draw/canvas";
import { Button, Menu, type MenuGroup } from "../ui/controls";
import { Icon } from "../ui/icons";
import { dropped, pickFiles, pickFolder } from "../files";
import { Check } from "./Check";
import type { DoubtKind } from "./engine/types";
import { KEY_LIST, handle } from "./keys";
import { Listen } from "./Listen";
import { type Step, mainKind } from "./model";
import { Order } from "./Order";
import { Overview } from "./Overview";
import { Save } from "./Save";
import {
  type State, acceptRecommended, chooseKind, chooseOrder, closeSession, declineAddress, dismiss, forgetSession, isReviewed, open, openAddress, openExample, openFolder, openRecent,
  openTrials, otherSessions, redo, saveCopy, setFilter, setStep, showVowel, store, undo, useTrials,
} from "./session";
import { canWrite } from "../files";

const KINDS: Record<DoubtKind, string> = {
  missing: "No speech or formants", jump: "Jump in F1 or F2", short: "Short vowel", long: "Long vowel", early: "Beginning missing", late: "End missing", range: "F1 out of range",
  edges: "Vowel edges uncertain", order: "Track off the formants", unlike: "Unlike the others", clipped: "Too loud", noise: "Noise or another voice",
};

const folder = () => void open(pickFolder());
const files = () => void open(pickFiles());

/** What the list at the left shows; computed again only when its sources change. */
function useCounts() {
  const history = useTrials((s) => s.history)!;
  const review = useTrials((s) => s.review);
  return useMemo(() => {
    const s = store.get();
    const left = openTrials(s);
    const open = new Set(left);
    const kinds = new Map<DoubtKind, number>();
    for (const q of review?.queue ?? []) {
      const kind = open.has(q.trial) && mainKind(q.doubts);
      if (kind) kinds.set(kind, (kinds.get(kind) ?? 0) + 1);
    }
    return { left: left.length, kinds: [...kinds].sort((a, b) => b[1] - a[1]) };
  }, [history, review]);
}

const goToStep = (step: Step) => (step === "order" ? chooseOrder() : setStep(step));

function Steps() {
  const step = useTrials((s) => s.step);
  const session = useTrials((s) => s.session)!;
  const vowel = useTrials((s) => s.vowel);
  const filter = useTrials((s) => s.filter);
  const heard = useTrials((s) => s.heard.size);
  const work = useTrials((s) => s.history!.present);
  const progress = useTrials((s) => s.progress);
  const reviewed = useTrials(isReviewed);
  const suggestions = useTrials((s) => s.suggestions);
  const { left, kinds } = useCounts();
  const item = (id: Step, label: string, count: ReactNode) => (
    <button type="button" className="step" aria-current={step === id && (id !== "check" || filter.by === "all") ? "step" : undefined} onClick={() => goToStep(id)}>
      <span className="text">{label}</span>
      <span className="count">{count}</span>
    </button>
  );
  const done = session.vowels.filter((v) => work.accepted[v.vowel]).length;
  return (
    <nav className="steps" aria-label="Steps">
      {item("listen", "Listen", `${heard}/${session.trials.filter((t) => !t.problem).length}`)}
      {item("order", "LPC order", `${done}/${session.vowels.length}`)}
      {session.vowels.map((v) => (
        <button key={v.vowel} type="button" className="part" aria-current={step === "order" && vowel === v.vowel ? "true" : undefined} onClick={() => showVowel(v.vowel)}>
          <span className="text">{v.vowel}</span>
          <span className="count">{work.accepted[v.vowel] ? `${work.settings.vowels[v.vowel]!.nlpc} ✓` : suggestions[v.vowel] ? `${suggestions[v.vowel]!.nlpc} suggested` : ""}</span>
        </button>
      ))}
      {item("check", "Check", reviewed ? `${left} left` : "")}
      {filter.by === "chosen" && <button type="button" className="part" aria-current={step === "check" ? "true" : undefined} onClick={() => setFilter(filter)}><span className="text">Selected trials</span><span className="count">{filter.trials.length}</span></button>}
      {kinds.map(([kind, n]) => (
        <button key={kind} type="button" className="part" aria-current={step === "check" && filter.by === "kind" && filter.kind === kind ? "true" : undefined} onClick={() => chooseKind(kind)}>
          <span className="text">{KINDS[kind]}</span>
          <span className="count">{n}</span>
        </button>
      ))}
      {item("overview", "Overview", "")}
      {item("save", "Save", "")}
      {progress.analysed < progress.total && (
        <p className="detail analysing" role="status">Analysed {progress.analysed} of {progress.total}<progress value={progress.analysed} max={progress.total} /></p>
      )}
    </nav>
  );
}

/** The same choice in one line. */
function NarrowSteps() {
  const s = useTrials((x) => x);
  const { left, kinds } = useCounts();
  const value = s.step === "order" ? `order/${s.vowel}` : s.step === "check" && s.filter.by === "kind" ? `check/${s.filter.kind}` : s.step;
  const choose = (v: string) => {
    const [step, part] = v.split("/") as [Step, string | undefined];
    if (step === "order" && part) showVowel(part);
    else if (step === "check" && part) chooseKind(part);
    else setStep(step);
  };
  return (
    <select aria-label="Step" value={value} onChange={(e) => choose(e.target.value)}>
      <option value="listen">Listen ({s.heard.size})</option>
      {s.session!.vowels.map((v) => <option key={v.vowel} value={`order/${v.vowel}`}>LPC order: {v.vowel}{s.history!.present.accepted[v.vowel] ? ` (${s.history!.present.settings.vowels[v.vowel]!.nlpc} ✓)` : s.suggestions[v.vowel] ? ` (${s.suggestions[v.vowel]!.nlpc} suggested)` : ""}</option>)}
      <option value="check">Check ({left})</option>
      {kinds.map(([k, n]) => <option key={k} value={`check/${k}`}>{KINDS[k]} ({n})</option>)}
      <option value="overview">Overview</option>
      <option value="save">Save</option>
    </select>
  );
}

function sessionMenu(s: State, narrow: boolean): MenuGroup[] {
  const several = s.opened !== null && !s.example;
  return [
    ...(narrow ? [{ items: [{ label: "Undo", disabled: !s.history!.past.length, onSelect: undo }, { label: "Redo", disabled: !s.history!.future.length, onSelect: redo }] }] : []),
    {
      items: [
        { label: "Accept all recommended", disabled: s.progress.analysed < s.progress.total, onSelect: () => void acceptRecommended() },
        ...(s.opened && !s.opened.folder.write && canWrite() ? [{ label: "Copy to a folder…", onSelect: () => void saveCopy() }] : []),
      ],
    },
    {
      items: [
        { label: "Open folder…", onSelect: folder },
        { label: "Open zip or files…", onSelect: files },
        ...(several ? [{ label: "Other sessions in this folder", onSelect: () => void otherSessions() }] : []),
        ...(!s.example ? [{ label: "Example session", onSelect: () => void openExample() }] : []),
        { label: "Close", onSelect: () => void closeSession() },
        { label: "Remove from this browser", onSelect: () => void forgetSession(s.key!) },
      ],
    },
    ...(s.recents.filter((r) => r.key !== s.key).length
      ? [{ heading: "Recent", items: s.recents.filter((r) => r.key !== s.key).map((r) => ({ label: r.name, detail: remaining(r), onSelect: () => void openRecent(r.key) })) }]
      : []),
  ];
}

const remaining = (r: { trials: number; left: number | null }) => (r.left === null ? `${r.trials} trials` : r.left ? `${r.left} of ${r.trials} left` : `${r.trials} trials, none left`);

function Simulated() {
  const what = useTrials((s) => s.session?.simulated);
  return what ? <span className="note" title={what}>Simulated session</span> : null;
}

function Top({ narrow }: { narrow: boolean }) {
  const s = useTrials((x) => x);
  if (!s.session || !s.history) {
    return <header className="top"><a className="home" href="./">Parla</a><h1>Trials</h1><span className="space" /></header>;
  }
  const note = <Simulated />;
  if (narrow) {
    return (
      <header className="top narrow">
        <div className="bar">
          <NarrowSteps />
          <Menu label="Menu" icon="more" bare align="right" groups={sessionMenu(s, true)} />
        </div>
      </header>
    );
  }
  return (
    <header className="top">
      <a className="home" href="./">Parla</a>
      <h1>Trials</h1>
      <div className="file">
        <Menu label={s.session.name} className="file-name" groups={sessionMenu(s, false)} />
        {note}
      </div>
      <div className="bar">
        <Button icon="undo" label="Undo" bare keys="Z" disabled={!s.history.past.length} onClick={undo} />
        <Button icon="redo" label="Redo" bare keys="Shift Z" disabled={!s.history.future.length} onClick={redo} />
        <Button label="Shortcuts" keys="?" onClick={() => store.set({ keys: true })} />
      </div>
    </header>
  );
}

function Start() {
  const recents = useTrials((s) => s.recents);
  const choice = useTrials((s) => s.choice);
  const address = useTrials((s) => s.address);
  if (address) {
    return (
      <div className="empty">
        <section>
          <h2>Open a session from {address.host}?</h2>
          <p className="address">{address.href}</p>
          <p>The file is downloaded from that server to this browser. Nothing is sent there but the request.</p>
          <div className="buttons">
            <Button label={`Download from ${address.host}`} primary onClick={() => void openAddress(address)} />
            <Button label="Cancel" onClick={declineAddress} />
          </div>
        </section>
      </div>
    );
  }
  if (choice) {
    return (
      <div className="empty">
        <section>
          <h2>{choice.sessions.length} sessions in {choice.opened.folder.name}</h2>
          <ul>
            {choice.sessions.map((s) => (
              <li key={s.path}>
                <button type="button" onClick={() => void openFolder(choice.opened, { session: s.path })}>
                  <span className="text">{s.path}</span>
                  <span className="detail">{s.work ? remaining(s.work) : "Not begun"}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      </div>
    );
  }
  return (
    <div className="empty">
      <p className="purpose">Check the formants of hundreds of short trials: listen, choose the LPC order, look at the doubtful ones, save.</p>
      <div className="buttons">
        <Button label="Open folder" primary onClick={folder} />
        <Button label="Open zip or files" onClick={files} />
        <Button label="Example session" onClick={() => void openExample()} />
      </div>
      <p>
        A session folder with expt.mat and data.mat, as recorded with Audapter, or a folder of WAV files with a table of words. Drop it here or choose it.
        Recordings stay in this browser, and the files are not changed.
      </p>
      {recents.length > 0 && (
        <section>
          <h2>Continue</h2>
          <ul>
            {recents.map((r) => (
              <li key={r.key}>
                <button type="button" onClick={() => void openRecent(r.key)}>
                  <span className="text">{r.name}</span>
                  <span className="detail">{remaining(r)}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

function KeyList() {
  const shown = useTrials((s) => s.keys);
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (shown) dialog.current?.showModal();
    else dialog.current?.close();
  }, [shown]);
  const close = () => store.set({ keys: false });
  return (
    <dialog ref={dialog} className="keys" aria-label="Shortcuts" onClose={close} onClick={(e) => e.target === dialog.current && close()} onKeyDown={(e) => e.key === "?" && close()}>
      <table>
        {KEY_LIST.map(([group, keys]) => (
          <tbody key={group}>
            <tr><th colSpan={2}>{group}</th></tr>
            {keys.map(([key, what]) => <tr key={key}><td><kbd>{key}</kbd></td><td>{what}</td></tr>)}
          </tbody>
        ))}
      </table>
      <Button label="Close" keys="Escape" onClick={close} />
    </dialog>
  );
}

function onKey(e: KeyboardEvent): void {
  const s = store.get();
  const key = e.key.toLowerCase();
  const control = e.ctrlKey || e.metaKey;
  const field = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
  if (s.history && !e.altKey && !s.keys && ((control && !(e.target instanceof HTMLInputElement && e.target.dataset.draft !== undefined)) || !field)) {
    if (key === "z") (e.shiftKey ? redo : undo)();
    else if (key === "y" && control) redo();
    else if (key === "?" && !control) store.set({ keys: true });
    else if (key === "o" && control) folder();
    else if (key === "s" && control) setStep("save");
    else return void handle(e);
    e.preventDefault();
  } else if (control && key === "o") {
    folder();
    e.preventDefault();
  } else if (!s.keys) handle(e);
}

export function App() {
  const root = useRef<HTMLDivElement>(null);
  const size = useSize(root);
  const [dropping, setDropping] = useState(false);
  const session = useTrials((s) => s.session);
  const step = useTrials((s) => s.step);
  const vowel = useTrials((s) => s.vowel);
  const busy = useTrials((s) => s.busy);
  const error = useTrials((s) => s.error);
  const notice = useTrials((s) => s.notice);
  const waiting = useTrials((s) => s.address !== null || s.choice !== null);

  useEffect(() => {
    const files = (t: DataTransfer | null) => t?.types.includes("Files") ?? false;
    const over = (e: DragEvent) => {
      if (!files(e.dataTransfer)) return;
      e.preventDefault();
      setDropping(true);
    };
    const leave = (e: DragEvent) => !e.relatedTarget && setDropping(false);
    const drop = (e: DragEvent) => {
      if (!files(e.dataTransfer)) return;
      e.preventDefault();
      setDropping(false);
      void open(dropped(e.dataTransfer!));
    };
    // A click on a control leaves the keyboard with the page, so that the keys still work.
    const press = (e: MouseEvent) => {
      if (!(e.target as Element).closest("button, summary")) return;
      e.preventDefault();
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    };
    addEventListener("keydown", onKey);
    addEventListener("dragover", over);
    addEventListener("dragleave", leave);
    addEventListener("drop", drop);
    addEventListener("mousedown", press);
    return () => {
      removeEventListener("keydown", onKey);
      removeEventListener("dragover", over);
      removeEventListener("dragleave", leave);
      removeEventListener("drop", drop);
      removeEventListener("mousedown", press);
    };
  }, []);

  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const narrow = (size?.width ?? innerWidth) < rem * 60;
  const text = error ?? notice;
  const content = !session || waiting ? (busy ? null : <Start />)
    : step === "listen" ? <Listen /> : step === "order" ? <Order key={vowel} /> : step === "check" ? <Check /> : step === "overview" ? <Overview /> : <Save />;
  return (
    <div ref={root} className={`app trials${narrow ? " narrow" : ""}${dropping ? " dropping" : ""}`}>
      <Top narrow={narrow} />
      {text && (
        <div className="message" role={error ? "alert" : "status"}>
          <span className="text">{text}</span>
          <button type="button" className="button bare" aria-label="Dismiss" onClick={dismiss}><Icon name="close" /></button>
        </div>
      )}
      {busy && (
        <div className="message" role="status">
          <span className="text">{busy.text}</span>
          {busy.fraction !== undefined && <progress value={busy.fraction} max={1} />}
        </div>
      )}
      <div className="content">
        {session && !waiting && (narrow ? <p className="which"><b>{session.name}</b> <Simulated /></p> : <Steps />)}
        {content}
      </div>
      <KeyList />
    </div>
  );
}
