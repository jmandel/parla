// Runs the aligner. Bundled by web/scripts/build-align.sh; started by index.ts.
import { Alignments, type Result, type Work } from "./aligner";
import { MissingDictionary } from "./espeak";

export type Request =
  | { aligner: WebAssembly.Module; synthesiser: WebAssembly.Module }
  | { name: string; data: Uint8Array }
  | { work: Work };

/** Of a `work` request. */
export type Reply =
  | { result: Result }
  /** This dictionary is needed too; then the same work again. */
  | { missing: string }
  /** Meant for the user. */
  | { error: string }
  /** A bug, or no more memory: this worker is of no further use. */
  | { crash: string };

let alignments: Alignments;

self.onmessage = ({ data }: MessageEvent<Request>) => {
  try {
    if ("aligner" in data) alignments = new Alignments(data.aligner, data.synthesiser);
    else if ("name" in data) alignments.add(data.name, data.data);
    else reply({ result: alignments.align(data.work) });
  } catch (e) {
    if (e instanceof MissingDictionary) reply({ missing: e.dictionary });
    else if (e instanceof Error && e.constructor === Error) reply({ error: e.message });
    else reply({ crash: String(e) });
  }
};

const reply = (message: Reply) => self.postMessage(message);
