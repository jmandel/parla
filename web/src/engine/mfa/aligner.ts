// Words and phones of an English text with their times in a recording, by the method and the model of the Montreal Forced Aligner
// (crates/parla-mfa). eSpeak says how words are pronounced that the dictionary does not have. Runs in a worker of its own (worker.ts).
import { STANDARD, Synthesiser } from "../align/espeak";
import type { Interval } from "../types";
import { Aligner, initSync } from "./pkg/parla_mfa.js";

export interface Alignment {
  /** Both cover the whole stretch without gaps. Silence has intervals of its own, without a label. */
  words: Interval[];
  phones: Interval[];
  /** From the first word to the end of the last. */
  sounding: { from: number; to: number };
  /** Those of the words that are not in the dictionary, at least in part: their phones are what eSpeak would say. */
  unknown: Interval[];
  /** Logarithm of the likelihood of a frame: in clear recordings about -47 with the right text, about -57 with another. */
  likelihood: number;
}

export interface Work {
  /** At 16 kHz, one channel: what the engine's `transcribeJob` gives for the part of the recording. */
  samples: Float32Array;
  from: number;
  to: number;
  text: string;
}

/** eSpeak's word for a phone. */
const PHONE = 7;
/** Numbers of an event; the name is in the last two. */
const EVENT = 6;
/** It speaks as for Praat's aligner, but takes no tags in the text. The speed does not matter. */
const VOICE = { ...STANDARD, language: "gmw/en-US", format: "text" } as const;
const WORDS_PER_MINUTE = 175;

export class Alignments {
  #aligner: Aligner;

  constructor(
    program: WebAssembly.Module,
    model: Uint8Array,
    dictionary: Uint8Array,
    private synthesiser: WebAssembly.Module,
    private voice: Uint8Array[],
  ) {
    initSync({ module: program });
    this.#aligner = new Aligner(model, dictionary);
  }

  align({ samples, from, to, text }: Work): Alignment {
    return this.#aligner.align(samples, from, to, text, this.#phones(this.#aligner.unknown(text))) as Alignment;
  }

  /** The names of the phones of each word, with spaces between them. */
  #phones(words: string[]): string[] {
    if (!words.length) return [];
    const synthesiser = new Synthesiser(this.synthesiser, this.voice);
    return words.map((word) => {
      try {
        const { events } = synthesiser.speak(VOICE, word, WORDS_PER_MINUTE);
        const names = [];
        for (let at = 0; at < events.length; at += EVENT) if (events[at] === PHONE) names.push(name(events.subarray(at + 4, at + EVENT)));
        return names.join(" ");
      } catch {
        // In another alphabet, for instance. The word counts as noise.
        return "";
      }
    });
  }
}

function name(numbers: Int32Array): string {
  const bytes = new Uint8Array(numbers.buffer, numbers.byteOffset, numbers.byteLength);
  const end = bytes.indexOf(0);
  return new TextDecoder().decode(end < 0 ? bytes : bytes.subarray(0, end));
}
