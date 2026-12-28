import { type ReactNode, useEffect, useRef, useState } from "react";
import {
  dismiss, escape, forgetRecent, openFiles, openRecent, play, redo, rename, setEditing, setMode, showAll, showSelection, start, stopPlaying, toggleLayer, undo, zoom,
} from "../actions";
import { batch, removeAll, useBatch } from "../batch";
import { clock } from "../format";
import { openSearch } from "../labels/actions";
import { openSample } from "../samples";
import { copy, cut, paste as pasteSound } from "../sound/edit";
import { type Layer, type Mode, type Origin, type SampleEntry, store, useApp } from "../store";
import { useSize } from "../draw/canvas";
import { Analyze, AnnotationBar } from "./Analyze";
import { BatchPanel, BatchView, saveBatch } from "./Batch";
import { Button, Menu, type MenuGroup } from "./controls";
import { Edit, EditPanel } from "./Edit";
import { exportGroups, saveResult, saveTextGrid } from "./exports";
import { openPicker } from "./files";
import { LabelPanes } from "./Labels";
import { MeasurementPanel } from "./Measurements";
import { Microphone } from "./Microphone";
import { SettingsList } from "./Settings";
import { playLast, useVowels } from "../vowels/state";
import { Icon } from "./icons";
import { SourceSelect, VowelBar, VowelPanel, VowelPlane, vowelExports } from "./Vowels";
import { WordLine } from "./Words";

const MODES: { id: Mode; label: string }[] = [
  { id: "analyze", label: "Analyze" },
  { id: "vowels", label: "Vowels" },
  { id: "edit", label: "Edit" },
  { id: "batch", label: "Batch" },
];

const record = () => {
  stopPlaying();
  dismiss();
  // The finished recording is shown analysed.
  store.set({ microphone: true, mode: "analyze" });
};

/** How a layer looks in the picture. */
function Sample({ layer }: { layer: Layer }) {
  const tracked = useApp((s) => s.formants.value?.tracked && !s.formants.value.refused);
  return (
    <svg className={`sample ${layer}`} viewBox="0 0 24 12" aria-hidden="true">
      {layer === "spectrogram" && <path d="M1 2h22M1 6h22M1 10h22" />}
      {layer === "pitch" && <path d="M1 9C7 9 9 3 14 3s6 3 9 3" />}
      {layer === "formants" && tracked && <path d="M1 4c7 0 9 5 22 4" />}
      {layer === "formants" && !tracked && [3, 8, 13, 18].map((x) => <circle key={x} cx={x + 1.5} cy={x % 2 ? 5 : 7} r="1.9" />)}
      {layer === "intensity" && <path d="M1 8C6 8 8 4 13 4s6 2 10 2" />}
    </svg>
  );
}

const LAYERS: { id: Layer; label: string }[] = [
  { id: "spectrogram", label: "Spectrogram" },
  { id: "pitch", label: "Pitch" },
  { id: "formants", label: "Formants" },
  { id: "intensity", label: "Intensity" },
];

const layerGroup = (layers: Record<Layer, boolean>): MenuGroup => ({
  heading: "Layers",
  items: LAYERS.map((l) => ({ label: l.label, checked: layers[l.id], sample: <Sample layer={l.id} />, onSelect: () => toggleLayer(l.id) })),
});

function Layers() {
  const layers = useApp((s) => s.layers);
  return (
    <fieldset className="layers">
      <legend className="hidden">Layers</legend>
      {LAYERS.map((l) => (
        <label key={l.id}>
          <input type="checkbox" checked={layers[l.id]} onChange={() => toggleLayer(l.id)} />
          <Sample layer={l.id} />
          {l.label}
        </label>
      ))}
    </fieldset>
  );
}

/** How much fits into the bar of a narrow screen, by its width in units of the text size. */
type Room = "wide" | "narrow" | "small" | "tiny";
const roomFor = (rems: number): Room => (rems >= 50 ? "wide" : rems >= 25 ? "narrow" : rems >= 17 ? "small" : "tiny");

const PLAY = ["Play", "Play selection", "Play from cursor"];

function Playback({ room, edit }: { room: Room; edit: boolean }) {
  const playing = useApp((s) => s.playing);
  const selection = useApp((s) => s.selection);
  const [what, setWhat] = useState<"original" | "result">("result");
  const button = (what: "original" | "result", label: string, options: { keys?: string; alternatives: string[]; bare?: boolean }) => {
    const on = playing?.what === what;
    return (
      <Button
        icon={on ? "stop" : "play"}
        label={on ? "Stop" : label}
        alternative={[...options.alternatives, "Stop"]}
        bare={options.bare}
        keys={options.keys}
        primary={what === "result" || !edit}
        onClick={() => (on ? stopPlaying() : void play(what))}
      />
    );
  };
  if (!edit) {
    // The same choice as in `play`.
    const label = !selection ? PLAY[0]! : selection.to > selection.from ? PLAY[1]! : PLAY[2]!;
    return button("original", label, { keys: "Space", alternatives: PLAY, bare: room === "tiny" });
  }
  if (room !== "wide") {
    return (
      <>
        <Button icon={playing ? "stop" : "play"} label={playing ? "Stop" : `Play ${what}`} bare primary onClick={() => (playing ? stopPlaying() : void play(what))} />
        <select aria-label="Sound" value={what} onChange={(e) => setWhat(e.target.value as typeof what)}>
          <option value="result">Result</option>
          <option value="original">Original</option>
        </select>
      </>
    );
  }
  return (
    <>
      {button("original", "Play original", { alternatives: ["Play original"] })}
      {button("result", "Play result", { keys: "Space", alternatives: ["Play result"] })}
      <Button label="Save result as WAV" onClick={saveResult} />
    </>
  );
}

/** What is edited. */
function Editing() {
  const editing = useApp((s) => s.editing);
  return (
    <select className="editing-choice" aria-label="Edit" value={editing} onChange={(e) => setEditing(e.target.value as typeof editing)}>
      <option value="pitch">Pitch and duration</option>
      <option value="formants">Formants</option>
      <option value="sound">Sound</option>
    </select>
  );
}

function StageBar({ room, edit }: { room: Room; edit: boolean }) {
  const selected = useApp((s) => s.selection !== null && s.selection.to > s.selection.from);
  const wide = room === "wide";
  const sound = useApp((s) => s.editing === "sound") && edit;
  return (
    <div className={`bar${room === "tiny" && edit ? " two-rows" : ""}`} role="toolbar" aria-label="Playback and view">
      {edit && <Editing />}
      <Playback room={room} edit={edit && !sound} />
      {sound && wide && <Button label="Save as WAV" onClick={saveResult} />}
      {(wide || (room === "narrow" && !edit)) && (
        <>
          <Button icon="zoomOut" label="Zoom out" bare keys="Ctrl wheel" onClick={() => zoom(1 / 1.5)} />
          <Button icon="zoomIn" label="Zoom in" bare keys="Ctrl wheel" onClick={() => zoom(1.5)} />
        </>
      )}
      {wide && <Button icon="all" label="Show all" bare onClick={showAll} />}
      {wide && <Button icon="selection" label="Zoom to selection" bare disabled={!selected} onClick={showSelection} />}
      {!(wide && edit) && <span className="space" />}
      {wide && !edit && <Layers />}
      {!wide && <Button icon="record" label="Record" bare={room === "tiny" && edit} onClick={record} />}
    </div>
  );
}

const shortDate = (t: number) => new Date(t).toLocaleDateString(undefined, { day: "numeric", month: "short" });

function recentGroup(recents: ReturnType<typeof store.get>["recents"], current?: string): MenuGroup {
  return {
    heading: "Recent",
    items: recents
      .filter((r) => r.key !== current)
      .map((r) => ({ label: r.name, detail: `${clock(r.duration)}, ${shortDate(r.opened)}`, onSelect: () => void openRecent(r.key) })),
  };
}

const fileItems = (key: string) => [
  // After the menu has given the keyboard back.
  { label: "Rename", onSelect: () => setTimeout(() => store.set({ renaming: true })) },
  { label: "Remove from this browser", onSelect: () => void forgetRecent(key) },
];

/** Long names may break after punctuation. */
const breakable = (name: string) => name.split(/(?<=[-_. ])/).flatMap((part, i) => (i ? [<wbr key={i} />, part] : [part]));

const sampleGroup = (samples: SampleEntry[]): MenuGroup => ({
  heading: "Samples",
  items: samples.map((s) => ({ label: s.title, about: s.shows, onSelect: () => void openSample(s.id) })),
});
const TRIALS = { label: "Trials", href: "./trials.html" };
const ABOUT = { label: "About Parla", href: "./about.html" };
const pages: MenuGroup = { items: [TRIALS, ABOUT] };
/** Where there is no room for the name at the left, which leads to the start page. */
const pagesNarrow: MenuGroup = { items: [TRIALS, { label: "Start page", href: "./" }, ABOUT] };

/** What is known about a bundled recording. */
function OriginNote({ origin }: { origin: Origin }) {
  return (
    <span className="note">
      {origin.natural ? "Natural speech" : "Synthetic speech"}, <a href={origin.source} target="_blank" rel="noreferrer">{origin.licence.replace(/ \(.*/, "")}</a>
    </span>
  );
}

function FileName({ narrow }: { narrow: boolean }) {
  const recording = useApp((s) => s.recording)!;
  const recents = useApp((s) => s.recents);
  const renaming = useApp((s) => s.renaming);
  if (renaming) {
    return (
      <input
        className="rename"
        aria-label="Name"
        defaultValue={recording.name}
        autoFocus
        onFocus={(e) => e.target.setSelectionRange(0, recording.name.replace(/\.[^.]+$/, "").length)}
        onKeyDown={(e) => {
          if (e.key === "Escape") e.currentTarget.value = recording.name;
          if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
        }}
        onBlur={(e) => rename(e.target.value.trim())}
      />
    );
  }
  return (
    <div className="file">
      {narrow ? <span className="file-name">{breakable(recording.name)}</span> : <Menu
        label={recording.name}
        className="file-name"
        groups={[
          { items: fileItems(recording.key) },
          ...(recents.length > 1 ? [recentGroup(recents, recording.key)] : []),
        ]}
      />}
      {recording.origin && <OriginNote origin={recording.origin} />}
    </div>
  );
}

function TopBar({ room }: { room: Room }) {
  const narrow = room !== "wide";
  const mode = useApp((s) => s.mode);
  const recording = useApp((s) => s.recording);
  const canUndo = useApp((s) => !!s.history?.past.length) && mode !== "batch";
  const canRedo = useApp((s) => !!s.history?.future.length) && mode !== "batch";
  const whole = useApp((s) => s);
  const samples = whole.samples;
  const microphone = useApp((s) => s.microphone);
  const showFile = !microphone && recording && mode !== "batch" && mode !== "vowels";
  const plane = !microphone && mode === "vowels";
  // What can be exported from there changes with it.
  useVowels((s) => s);
  const measured = useBatch((s) => s.files.length > 0 && !s.running);
  if (narrow) {
    const selected = whole.selection !== null && whole.selection.to > whole.selection.from;
    const groups: MenuGroup[] = plane ? [
      ...vowelExports(),
      { items: [{ label: "Undo", disabled: !canUndo, onSelect: undo }, { label: "Redo", disabled: !canRedo, onSelect: redo }, { label: "Open…", onSelect: openPicker }, { label: "Record", onSelect: record }] },
      sampleGroup(samples),
      pagesNarrow,
    ] : mode === "batch" ? [
      {
        items: [
          { label: "Export CSV", disabled: !measured, onSelect: saveBatch },
          { label: "Remove all", disabled: !measured, onSelect: removeAll },
        ],
      },
      sampleGroup(samples),
      pagesNarrow,
    ] : [
      {
        items: [
          { label: "Undo", disabled: !canUndo, onSelect: undo },
          { label: "Redo", disabled: !canRedo, onSelect: redo },
          { label: "Open…", onSelect: openPicker },
          // With a recording open, the bar has it.
          ...(showFile ? [] : [{ label: "Record", onSelect: record }]),
          ...(showFile
            ? [
                ...(mode === "edit" || room !== "narrow" ? [{ label: "Zoom in", onSelect: () => zoom(1.5) }, { label: "Zoom out", onSelect: () => zoom(1 / 1.5) }] : []),
                { label: "Show all", onSelect: showAll },
                { label: "Zoom to selection", disabled: !selected, onSelect: showSelection },
              ]
            : []),
          ...(showFile && mode === "edit" ? [{ label: "Save result as WAV", onSelect: saveResult }] : []),
        ],
      },
      ...(showFile && mode === "analyze" ? [layerGroup(whole.layers), ...exportGroups(whole)] : []),
      ...(showFile && whole.recents.length > 1 ? [recentGroup(whole.recents, recording.key)] : []),
      ...(showFile ? [{ items: fileItems(recording.key) }] : []),
      sampleGroup(samples),
      pagesNarrow,
    ];
    return (
      <header className="top narrow">
        <div className="bar">
          <select aria-label="Mode" disabled={microphone} value={mode} onChange={(e) => setMode(e.target.value as Mode)}>
            {MODES.map((m) => (
              <option key={m.id} value={m.id}>{m.label}</option>
            ))}
          </select>
          {!microphone && <Menu label="Menu" icon="more" bare align="right" groups={groups} />}
        </div>
        {showFile && <FileName narrow />}
        {plane && <div className="file"><SourceSelect /></div>}
      </header>
    );
  }
  return (
    <header className="top">
      {/* Leaving the page would end a recording. */}
      {microphone ? <span className="home">Parla</span> : <a className="home" href="./">Parla</a>}
      <nav className="modes" aria-label="Mode">
        {MODES.map((m) => (
          <button key={m.id} type="button" disabled={microphone} aria-current={mode === m.id ? "page" : undefined} onClick={() => setMode(m.id)}>
            {m.label}
          </button>
        ))}
      </nav>
      {showFile ? <FileName narrow={false} /> : plane ? <div className="file"><SourceSelect /></div> : <span className="space" />}
      {plane && (
        <div className="bar">
          <Button label="Open" keys="Ctrl O" onClick={openPicker} />
          <Button label="Record" onClick={record} />
          <Menu label="Export" align="right" groups={vowelExports()} />
        </div>
      )}
      {showFile && (
        <div className="bar">
          {recording && (
            <>
              <Button icon="undo" label="Undo" bare keys="Ctrl Z" disabled={!canUndo} onClick={undo} />
              <Button icon="redo" label="Redo" bare keys="Ctrl Shift Z" disabled={!canRedo} onClick={redo} />
              <Button label="Open" keys="Ctrl O" onClick={openPicker} />
              <Button label="Record" onClick={record} />
            </>
          )}
          {recording && mode === "analyze" && <Menu label="Export" align="right" groups={exportGroups(whole)} />}
        </div>
      )}
      {!microphone && <Menu label="Samples and about" icon="more" bare align="right" groups={[sampleGroup(samples), pages]} />}
    </header>
  );
}

function Empty() {
  const recents = useApp((s) => s.recents);
  const samples = useApp((s) => s.samples);
  const crashedWith = useApp((s) => s.crashedWith);
  return (
    <div className="empty">
      {crashedWith && (
        <section role="alert">
          <p className="problem">The page failed with {crashedWith.name}.</p>
          <div className="buttons">
            <Button label="Open the last recording again" onClick={() => void openRecent(crashedWith.key)} />
            <Button label="Remove it" onClick={() => void forgetRecent(crashedWith.key)} />
          </div>
        </section>
      )}
      <div className="buttons">
        <Button label="Record" primary onClick={record} />
        <Button label="Open a file" onClick={openPicker} />
      </div>
      <p>WAV, AIFF, FLAC, MP3, OGG, M4A and what phones record. Recordings stay in this browser.</p>
      {samples.length > 0 && (
        <section>
          <h2>Samples</h2>
          <ul>
            {samples.map((s) => (
              <li key={s.id}>
                <button type="button" onClick={() => void openSample(s.id)}>
                  <span className="text">
                    {s.title}
                    <span className="about">{s.shows}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {recents.length > 0 && (
        <section>
          <h2>Recent</h2>
          <ul>
            {recents.map((r) => (
              <li key={r.key}>
                <button type="button" onClick={() => void openRecent(r.key)}>
                  <span className="text">{r.name}</span>
                  <span className="detail">{clock(r.duration)}, {shortDate(r.opened)}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

function Message() {
  const error = useApp((s) => s.error);
  const notice = useApp((s) => s.notice);
  const offerUndo = useApp((s) => s.offerUndo);
  const text = error ?? notice;
  if (!text) return null;
  return (
    <div className="message" role={error ? "alert" : "status"}>
      <span className="text">{text}</span>
      {!error && offerUndo && <Button label="Undo" name="Undo this step" onClick={undo} />}
      <button type="button" className="button bare" aria-label="Dismiss" onClick={dismiss}>
        <Icon name="close" />
      </button>
    </div>
  );
}

const typing = (e: Event) => {
  const el = e.target as HTMLElement;
  return el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.type !== "checkbox");
};

function onKey(e: KeyboardEvent): void {
  const s = store.get();
  if (e.ctrlKey || e.metaKey) {
    const key = e.key.toLowerCase();
    const draft = e.target instanceof HTMLTextAreaElement || (e.target instanceof HTMLInputElement && (e.target.dataset.draft !== undefined || !e.target.classList.contains("number")));
    if (key === "o") openPicker();
    else if (key === "s") {
      if (s.mode === "vowels") return;
      if (s.mode === "batch") {
        if (batch.get().files.length) saveBatch();
      } else if (s.recording) (s.mode === "edit" ? saveResult : saveTextGrid)();
    } else if (key === "z" && !draft && s.mode !== "batch") (e.shiftKey ? redo : undo)();
    else if (key === "f" && s.mode === "analyze" && s.history?.present.tiers.length && !s.microphone) openSearch();
    else if (key === "y" && !draft && s.mode !== "batch") redo();
    else return;
    e.preventDefault();
    return;
  }
  const el = e.target as HTMLElement;
  if (s.mode === "vowels" && !s.microphone && !typing(e) && !e.altKey) {
    if (e.key === "Escape") stopPlaying();
    else if (e.key === " " && !el.closest("button, summary, input")) {
      e.preventDefault();
      if (s.playing) stopPlaying();
      else playLast();
    }
    return;
  }
  if (typing(e) || e.altKey || !s.recording || s.mode === "batch" || s.microphone) return;
  if (e.key === "Escape") escape();
  else if (e.key === " " && !el.closest("button, summary, input")) {
    if (s.playing) stopPlaying();
    else void play(s.mode === "edit" ? "result" : "original");
    e.preventDefault();
  }
}

export function App() {
  const root = useRef<HTMLDivElement>(null);
  const size = useSize(root);
  const [dropping, setDropping] = useState(false);
  const mode = useApp((s) => s.mode);
  const recording = useApp((s) => s.recording);
  const microphone = useApp((s) => s.microphone);
  const busy = useApp((s) => s.busy);
  const history = useApp((s) => s.history);

  useEffect(() => {
    void start();
    const files = (t: DataTransfer | null) => t?.types.includes("Files") ?? false;
    const over = (e: DragEvent) => {
      if (!files(e.dataTransfer)) return;
      e.preventDefault();
      setDropping(true);
    };
    const leave = (e: DragEvent) => !e.relatedTarget && setDropping(false);
    const take = async (list: FileList) => {
      if (store.get().mode === "batch") return (await import("../batch")).addFiles([...list]);
      return openFiles(list);
    };
    const drop = (e: DragEvent) => {
      if (!files(e.dataTransfer)) return;
      e.preventDefault();
      setDropping(false);
      void take(e.dataTransfer!.files);
    };
    /** Whether Ctrl X, C and V mean the sound: in Edit, Sound, unless somebody works with text. */
    const forSound = (e: Event) => {
      const s = store.get();
      return s.mode === "edit" && s.editing === "sound" && !!s.recording && !typing(e) && !getSelection()?.toString();
    };
    const taken = (e: ClipboardEvent) => {
      const s = store.get();
      if (!forSound(e) || !s.selection || s.selection.from === s.selection.to) return;
      e.preventDefault();
      // What was in the clipboard of the system is replaced, so that Ctrl V cannot bring back a file from before.
      e.clipboardData?.setData("text/plain", `${s.recording!.name} ${s.selection.from.toFixed(3)}-${s.selection.to.toFixed(3)} s`);
      (e.type === "cut" ? cut : copy)();
    };
    const paste = (e: ClipboardEvent) => {
      if (!e.clipboardData?.files.length) {
        if (!forSound(e)) return;
        e.preventDefault();
        return pasteSound();
      }
      e.preventDefault();
      void take(e.clipboardData.files);
    };
    // A click on a control leaves the keyboard with the signal, so that Space still plays.
    const press = (e: MouseEvent) => {
      if (!(e.target as Element).closest("button, summary, label, input[type=checkbox]")) return;
      e.preventDefault();
      // A symbol goes into the label that is being edited.
      if ((e.target as Element).closest(".symbols")) return;
      // A number that is still being typed counts.
      if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
    };
    addEventListener("keydown", onKey);
    addEventListener("dragover", over);
    addEventListener("dragleave", leave);
    addEventListener("drop", drop);
    addEventListener("paste", paste);
    addEventListener("copy", taken);
    addEventListener("cut", taken);
    addEventListener("mousedown", press);
    return () => {
      removeEventListener("keydown", onKey);
      removeEventListener("dragover", over);
      removeEventListener("dragleave", leave);
      removeEventListener("drop", drop);
      removeEventListener("paste", paste);
      removeEventListener("copy", taken);
      removeEventListener("cut", taken);
      removeEventListener("mousedown", press);
    };
  }, []);

  const prediction = useApp((s) => s.spectrumOpen && s.spectrumType === "prediction");
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const room = roomFor((size?.width ?? innerWidth) / rem);
  const narrow = room !== "wide";

  let content: ReactNode;
  if (microphone) content = <Microphone />;
  else if (mode === "batch") {
    content = (
      <>
        <BatchView narrow={narrow} />
        <aside className="panel"><BatchPanel /></aside>
      </>
    );
  } else if (mode === "vowels") {
    content = (
      <>
        <main className="vowels">
          <VowelBar narrow={narrow} small={room === "small" || room === "tiny"} />
          <VowelPlane />
        </main>
        <aside className="panel" aria-label="Vowels"><VowelPanel narrow={narrow} /></aside>
      </>
    );
  } else if (!recording || !history) content = busy ? null : <Empty />;
  else {
    const edit = mode === "edit";
    content = (
      <>
        <main>
          <StageBar room={room} edit={edit} />
          {edit ? <Edit key={recording.info.id} info={recording.info} /> : <Analyze key={recording.info.id} info={recording.info} />}
          {!edit && <WordLine />}
          {!edit && <AnnotationBar narrow={narrow} />}
        </main>
        <aside className="panel" aria-label="Measurements and settings">
          {edit ? <EditPanel /> : (
            <>
              <LabelPanes />
              <MeasurementPanel />
              <SettingsList doc={history.present} prediction={prediction} />
            </>
          )}
        </aside>
      </>
    );
  }
  return (
    <div ref={root} className={`app${narrow ? " narrow" : ""}${dropping ? " dropping" : ""}`}>
      <TopBar room={room} />
      <Message />
      {busy && <div className="message" role="status"><span className="text">{busy}</span></div>}
      <div key={mode} className="content">{content}</div>
    </div>
  );
}
