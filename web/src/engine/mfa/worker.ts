// Runs the MFA aligner. Bundled by web/scripts/build-mfa.sh; started by index.ts.
import { type Alignment, Alignments, type Work } from "./aligner";

export type Request =
  | { program: WebAssembly.Module; model: Uint8Array; dictionary: Uint8Array; synthesiser: WebAssembly.Module; voice: Uint8Array[] }
  | { work: Work };

/** Of a `work` request. */
export type Reply =
  | { alignment: Alignment }
  /** Meant for the user. */
  | { error: string }
  /** A bug, or no more memory: this worker is of no further use. */
  | { crash: string };

let alignments: Alignments;
const reply = (message: Reply) => self.postMessage(message);

self.onmessage = ({ data }: MessageEvent<Request>) => {
  try {
    if ("program" in data) alignments = new Alignments(data.program, data.model, data.dictionary, data.synthesiser, data.voice);
    else reply({ alignment: alignments.align(data.work) });
  } catch (e) {
    if (e instanceof Error && e.constructor === Error) reply({ error: e.message });
    else reply({ crash: String(e) });
  }
};
