// Words and phones of a text with their times in a recording, as Praat's "Align interval" gives them. Runs in a worker
// of its own (worker.ts), which holds no recordings.
import type { Interval, TextGrid } from "../types";
import { Aligner, initSync, insertAlignment, separateSilence } from "./pkg/parla_align.js";
import { STANDARD, Synthesiser, type Voice } from "./espeak";

export interface Alignment {
  /** Both cover the whole interval without gaps: silence belongs to the first and the last word, and pauses to the words around them. */
  words: Interval[];
  phones: Interval[];
  /** Where the sound starts and ends by its loudness. Praat does not tell this. */
  sounding: { from: number; to: number };
}

export interface Work {
  /** What the engine's `alignJob` gives for the part of the recording. */
  job: Float64Array;
  text: string;
  /** Such as "gmw/en-US". */
  language: string;
  voice?: Partial<Voice>;
  separateSilence?: boolean;
  into?: { grid: TextGrid; tier: number; interval: number };
}

export interface Result {
  alignment: Alignment;
  grid?: TextGrid;
}

/** How often Praat tries. */
const TRIES = 5;

export class Alignments {
  /** "common" and dictionaries. */
  #data = new Map<string, Uint8Array>();

  constructor(
    aligner: WebAssembly.Module,
    private synthesiser: WebAssembly.Module,
  ) {
    initSync({ module: aligner });
  }

  add(name: string, data: Uint8Array): void {
    this.#data.set(name, data);
  }

  /** Throws `MissingDictionary` if the synthesiser needs data that were not added. */
  align({ job, text, language, voice, separateSilence: separate, into }: Work): Result {
    const aligner = new Aligner(job, text);
    try {
      // A new synthesiser each time, so that the result does not depend on what was aligned before.
      const synthesiser = new Synthesiser(this.synthesiser, [...this.#data.values()]);
      let alignment = tries(aligner, synthesiser, text, { ...STANDARD, ...voice, language });
      if (separate) alignment = separateSilence(alignment);
      return { alignment, grid: into && insertAlignment(into.grid, into.tier, into.interval, alignment) };
    } finally {
      aligner.free();
    }
  }
}

function tries(aligner: Aligner, synthesiser: Synthesiser, text: string, voice: Voice): Alignment {
  let reason = "";
  for (let i = 0; i < TRIES; i++) {
    const speech = synthesiser.speak(voice, text, aligner.wordsPerMinute);
    const outcome = aligner.align(speech.sampleRate, speech.samples, speech.events) as { alignment: Alignment } | { again: string };
    if ("alignment" in outcome) return outcome.alignment;
    reason = outcome.again;
  }
  throw new Error(reason);
}
