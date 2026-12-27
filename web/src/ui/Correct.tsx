// In the panel: correcting pitch and pulses, and what was corrected.
import type { ReactNode } from "react";

import type { PitchChange } from "../engine/types";
import {
  addPitchStep, correctPulses, movePitch, toggleCorrecting, uncorrectPitch, uncorrectPulses,
} from "../sound/correct";
import { useApp, useDoc } from "../store";
import { Button, Operation } from "./controls";

const MOVES: [Extract<PitchChange, { move: unknown }>["move"], string][] = [
  ["octaveUp", "Octave up"], ["octaveDown", "Octave down"], ["fifthUp", "Fifth up"], ["fifthDown", "Fifth down"], ["voice", "Voice"], ["unvoice", "Unvoice"], ["measured", "As measured"],
];
const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** What was corrected, always in sight, with a way back. */
function Corrected({ children, undo }: { children: ReactNode; undo: () => void }) {
  return <p className="hint">{children} <button type="button" className="link" onClick={undo}>Undo all</button></p>;
}

export function CorrectPitch() {
  const open = useApp((s) => s.correcting === "pitch");
  const { pitchEdits } = useDoc();
  const fitted = useApp((s) => s.pitchFit.value);
  const chosen = useApp((s) => s.selection !== null);
  const lost = fitted?.lost.length ?? 0;
  const steps = pitchEdits?.steps.length ?? 0;
  const frames = (pitchEdits?.corrections.length ?? 0) - lost;
  return (
    <>
      <button type="button" className="more" aria-expanded={open} onClick={() => toggleCorrecting("pitch")}>Correct pitch</button>
      {open && (
        <>
          <p className="hint">Click a candidate to choose it. Zoom in until they show as dots.</p>
          <div className="moves" role="group" aria-label={chosen ? "For the selection" : "For the whole recording"}>
            {MOVES.map(([move, label]) => <Button key={move} label={label} onClick={() => movePitch(move)} />)}
          </div>
          <div className="moves" role="group" aria-label="Whole contour">
            <Button label="Kill octave jumps" onClick={() => addPitchStep({ kind: "killOctaveJumps" })} />
            <Button label="Interpolate" onClick={() => addPitchStep({ kind: "interpolate" })} />
          </div>
          <Operation unit="Hz" initial={10} min={0.1} action="Smooth" apply={(bandwidth) => addPitchStep({ kind: "smooth", bandwidth })} />
        </>
      )}
      {pitchEdits && (
        <Corrected undo={uncorrectPitch}>
          {[frames > 0 && `${count(frames, "frame")} corrected`, steps > 0 && `contour changed by ${count(steps, "command")}`].filter(Boolean).join(", ")}
          {lost > 0 && `${frames > 0 || steps > 0 ? "; " : ""}${count(lost, "correction does", "corrections do")} not fit this analysis`}.
        </Corrected>
      )}
    </>
  );
}

export function CorrectPulses() {
  const open = useApp((s) => s.correcting === "pulses");
  const { pulseEdits } = useDoc();
  const lost = useApp((s) => s.pulseFit.value?.lost.length ?? 0);
  const selection = useApp((s) => s.selection);
  const range = selection && selection.to > selection.from ? selection : null;
  const [added, removed] = [pulseEdits?.added.length ?? 0, (pulseEdits?.removed.length ?? 0) - lost];
  return (
    <>
      <button type="button" className="more" aria-expanded={open} onClick={() => toggleCorrecting("pulses")}>Correct pulses</button>
      {open && (
        <>
          <p className="hint">The pulses are lines in the waveform. Zoom in until they show.</p>
          <div className="moves">
            <Button label="Add pulse" disabled={!selection || range !== null} onClick={() => correctPulses({ add: selection!.from })} />
            <Button label={range ? "Remove pulses" : "Remove pulse"} disabled={!selection} onClick={() => correctPulses(range ? { remove: range } : { removeNear: selection!.from })} />
            <Button label="As measured" disabled={!range || !pulseEdits} onClick={() => correctPulses({ measured: range! })} />
          </div>
        </>
      )}
      {pulseEdits && (
        <Corrected undo={uncorrectPulses}>
          Pulses corrected by hand: {[added > 0 && `${added} added`, removed > 0 && `${removed} removed`, lost > 0 && `${lost} not found in this analysis`].filter(Boolean).join(", ")}.
        </Corrected>
      )}
    </>
  );
}
