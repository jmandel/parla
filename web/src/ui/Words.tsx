// The words of the recording in one line. Changing them and pressing Enter labels words and phones.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { focusItem } from "../actions";
import { ALIGN_LANGUAGES } from "../engine/align";
import type { IntervalTier } from "../engine/types";
import { fixed } from "../format";
import { store, useApp, useDoc } from "../store";
import { intervalAt, isUnsure, textOf, tokens } from "../words/realign";
import { alignAgain, chooseAutoWords, closeWords, findWords, knowDownload, setWords, stopAligning, wordTiers, words } from "../words/words";
import { Button, Menu } from "./controls";
import { Icon } from "./icons";

const LANGUAGES = [...ALIGN_LANGUAGES].sort((a, b) => a.name.localeCompare(b.name));
/** So many unsure words are named; more have only their dots. */
const UNSURE = 6;
const mb = (bytes: number) => fixed(bytes / 1e6, 1);

export function WordLine() {
  const doc = useDoc();
  const { open, range, busy, download, findDownload, none } = useSyncExternalStore(words.subscribe, words.get);
  const language = useApp((s) => s.wordLanguage);
  const praatSilence = useApp((s) => s.praatSilence);
  const autoWords = useApp((s) => s.autoWords);
  const at = wordTiers(doc.tiers, doc.words);
  const labelled = at ? textOf(doc.tiers[at.words] as IntervalTier) : "";
  const [draft, setDraft] = useState(labelled);
  const field = useRef<HTMLTextAreaElement>(null);
  // Undo, or a label changed in the tier, changes the line too.
  useEffect(() => setDraft(labelled), [labelled]);
  const shown = open || !!at;
  useEffect(() => {
    if (shown) void knowDownload();
  }, [shown, language]);
  if (!shown) return null;

  const changed = tokens(draft).join(" ") !== labelled;
  const apply = () => {
    if (changed) void setWords(draft);
    document.getElementById("tracks")?.focus({ preventScroll: true });
  };
  // Another language or rule for silence counts for what is there too.
  const choose = (patch: { wordLanguage?: string; praatSilence?: boolean }) => {
    store.set(patch);
    if (at && labelled) void alignAgain();
  };
  const tier = at ? (doc.tiers[at.words] as IntervalTier) : null;
  const unsure = tier?.intervals.flatMap((v, item) => (isUnsure(doc.words!.unsure, v) ? [{ item, text: v.text }] : [])) ?? [];
  const canFind = findDownload !== null;
  const asks = canFind && autoWords === null && !labelled && !busy;
  const note = busy
    ? busy.step === "download" ? `Downloading, ${mb(busy.loaded)} of ${mb(busy.total)} MB` : busy.step === "transcribe" ? `Finding the words${busy.done > 0 && busy.done < 1 ? `, ${fixed(100 * busy.done, 0)} %` : ""}` : "Finding the boundaries"
    : none ? "No words were found. Type what is said."
    : !at && download && !asks ? `Downloads ${mb(download)} MB the first time. The sound stays on this device.` : null;
  return (
    <div className="word-line" role="group" aria-label="Words">
      {asks && (
        <div className="bar ask-words">
          <span>
            Find the words in recordings automatically?{" "}
            <span className="hint">{findDownload ? `Downloads ${fixed((findDownload + (download ?? 0)) / 1e6, 0)} MB, once. ` : ""}The sound stays on this device.</span>
          </span>
          <Button label="Find words" primary onClick={() => chooseAutoWords(true)} />
          <Button label="No" onClick={() => chooseAutoWords(false)} />
        </div>
      )}
      <div className="bar">
        <textarea
          ref={field}
          rows={1}
          aria-label="Words"
          placeholder={range ? "Type what is said in the selection" : "Type what is said"}
          value={draft}
          autoComplete="off"
          spellCheck={false}
          enterKeyHint="done"
          onChange={(e) => setDraft(e.target.value)}
          onClick={(e) => {
            // A click on a word also selects it in the recording.
            if (!tier || changed || e.currentTarget.selectionStart !== e.currentTarget.selectionEnd) return;
            const item = intervalAt(tier, draft, e.currentTarget.selectionStart);
            if (item >= 0) focusItem(at!.words, item);
          }}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter") {
              e.preventDefault();
              apply();
            } else if (e.key === "Escape") {
              setDraft(labelled);
              document.getElementById("tracks")?.focus({ preventScroll: true });
            }
          }}
        />
        {!busy && canFind && !asks && !labelled && !changed && <Button label="Find words" onClick={() => void findWords()} />}
        {busy ? <Button label="Stop" alternative="Label words" onClick={stopAligning} /> : (
          <Button label={at ? "Update" : "Label words"} alternative="Label words" keys="Enter" primary={changed && !asks} disabled={!changed} onClick={apply} />
        )}
        <Menu
          label="Settings for words"
          icon="more"
          bare
          align="right"
          groups={[
            { items: [
              ...(canFind ? [
                { label: "Find the words again", disabled: !!busy, onSelect: () => void findWords() },
                { label: "Find words in new recordings", checked: !!autoWords, onSelect: () => store.set({ autoWords: !autoWords }) },
              ] : []),
              { label: "Align all words again", disabled: !labelled || !!busy, onSelect: () => void alignAgain() },
              { label: "Silence belongs to the outer words, as in Praat", checked: praatSilence, onSelect: () => choose({ praatSilence: !praatSilence }) },
            ] },
          ]}
        />
        {!at && (
          <button type="button" className="button bare" aria-label="Close words" onClick={closeWords}><Icon name="close" /></button>
        )}
      </div>
      <div className="bar about-words">
        <select aria-label="Language" value={language} onChange={(e) => choose({ wordLanguage: e.target.value })}>
          {LANGUAGES.map((l) => <option key={l.code} value={l.code}>{l.name}</option>)}
        </select>
        <span className="hint" role="status">{note}</span>
        {!note && unsure.length > 0 && (
          <span className="unsure">
            <span className="hint">Not sure of</span>
            {unsure.slice(0, UNSURE).map((u) => (
              <button key={u.item} type="button" className="link" onClick={() => focusItem(at!.words, u.item)}>{u.text}</button>
            ))}
            {unsure.length > UNSURE && <span className="hint">and {unsure.length - UNSURE} more, with dots below</span>}
          </span>
        )}
      </div>
    </div>
  );
}
