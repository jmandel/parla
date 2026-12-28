// The words of the recording in one line. Changing them and pressing Enter labels words and phones.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { ALIGN_LANGUAGES } from "../engine/align";
import type { IntervalTier } from "../engine/types";
import { fixed } from "../format";
import { store, useApp, useDoc } from "../store";
import { intervalAt, isUnsure, textOf, tokens } from "../words/realign";
import { MFA_LANGUAGES } from "../engine/mfa";
import { alignAgain, closeWords, findWords, knowDownload, setWords, showWord, stopAligning, usesMfa, wordTiers, words } from "../words/words";
import { Button, Menu } from "./controls";
import { Icon } from "./icons";

const LANGUAGES = [...ALIGN_LANGUAGES].sort((a, b) => a.name.localeCompare(b.name));
/** So many unsure words are named; more have only their dots. */
const UNSURE = 6;
const mb = (bytes: number) => fixed(bytes / 1e6, 1);

export function WordLine() {
  const doc = useDoc();
  const { open, range, busy, download, findDownload, none, guessed } = useSyncExternalStore(words.subscribe, words.get);
  const language = useApp((s) => s.wordLanguage);
  const praatSilence = useApp((s) => s.praatSilence);
  const autoWords = useApp((s) => s.autoWords);
  const mfa = useApp(usesMfa);
  const at = wordTiers(doc.tiers, doc.words);
  const labelled = at ? textOf(doc.tiers[at.words] as IntervalTier) : "";
  const [draft, setDraft] = useState(labelled);
  const field = useRef<HTMLTextAreaElement>(null);
  // Undo, or a label changed in the tier, changes the line too.
  useEffect(() => setDraft(labelled), [labelled]);
  const shown = open || !!at;
  useEffect(() => {
    if (shown) void knowDownload();
  }, [shown, language, mfa]);
  if (!shown) return null;

  const changed = tokens(draft).join(" ") !== labelled;
  const apply = () => {
    if (changed) void setWords(draft);
    document.getElementById("tracks")?.focus({ preventScroll: true });
  };
  // Another language, method or rule for silence counts for what is there too.
  const choose = (patch: { wordLanguage?: string; praatSilence?: boolean; aligner?: "mfa" | "praat" }) => {
    store.set(patch);
    if (at && labelled) void alignAgain();
  };
  const tier = at ? (doc.tiers[at.words] as IntervalTier) : null;
  const unsure = tier?.intervals.flatMap((v, item) => (isUnsure(doc.words!.unsure, v) ? [{ item, text: v.text }] : [])) ?? [];
  const unknown = tier?.intervals.flatMap((v, item) => (guessed.some((g) => g.time > v.start && g.time < v.end && g.text === v.text) ? [{ item, text: v.text }] : [])) ?? [];
  const canFind = findDownload !== null;
  const note = busy
    ? busy.step === "download" ? `Downloading, ${mb(busy.loaded)} of ${mb(busy.total)} MB` : busy.step === "transcribe" ? `Finding the words${busy.done > 0 && busy.done < 1 ? `, ${fixed(100 * busy.done, 0)} %` : ""}` : "Finding the boundaries"
    : none ? "No words were found. Type what is said."
    : !at && download ? `Downloads ${mb(download)} MB the first time. The sound stays on this device.` : null;
  return (
    <div className="word-line" role="group" aria-label="Words">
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
            if (item >= 0) showWord(at!.words, item);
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
        {!busy && canFind && !labelled && !changed && <Button label="Find words" onClick={() => void findWords()} />}
        {busy ? <Button label="Stop" alternative="Label words" onClick={stopAligning} /> : (
          <Button label={at ? "Update" : "Label words"} alternative="Label words" keys="Enter" primary={changed} disabled={!changed} onClick={apply} />
        )}
        <Menu
          label="More about words"
          icon="more"
          bare
          align="right"
          groups={[
            { items: [
              ...(canFind ? [
                { label: "Find the words again", disabled: !!busy, onSelect: () => void findWords() },
                { label: "Find words in new recordings", checked: autoWords, onSelect: () => store.set({ autoWords: !autoWords }) },
              ] : []),
              { label: "Align all words again", disabled: !labelled || !!busy, onSelect: () => void alignAgain() },
              ...(mfa ? [] : [{ label: "Silence belongs to the outer words, as in Praat", checked: praatSilence, onSelect: () => choose({ praatSilence: !praatSilence }) }]),
            ] },
            ...(MFA_LANGUAGES.includes(language) ? [{ heading: "Boundaries", items: [
              { label: "Montreal Forced Aligner", checked: mfa, onSelect: () => mfa || choose({ aligner: "mfa" }) },
              { label: "Praat’s aligner", checked: !mfa, onSelect: () => mfa && choose({ aligner: "praat" }) },
            ] }] : []),
          ]}
        />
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
              <button key={u.item} type="button" className="link" onClick={() => showWord(at!.words, u.item)}>{u.text}</button>
            ))}
            {unsure.length > UNSURE && <span className="hint">and {unsure.length - UNSURE} more, with dots below</span>}
          </span>
        )}
        {!note && unknown.length > 0 && (
          <span className="unsure">
            <span className="hint">Not in the dictionary, so the sounds are a guess:</span>
            {unknown.slice(0, UNSURE).map((u) => (
              <button key={u.item} type="button" className="link" onClick={() => showWord(at!.words, u.item)}>{u.text}</button>
            ))}
            {unknown.length > UNSURE && <span className="hint">and {unknown.length - UNSURE} more</span>}
          </span>
        )}
        {!at && (
          <button type="button" className="button bare close-words" aria-label="Close words" onClick={closeWords}><Icon name="close" /></button>
        )}
      </div>
    </div>
  );
}
