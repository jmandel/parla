// Runs the recogniser. Bundled by web/scripts/build-transcribe.sh; started by index.ts.
import { initSync, Recogniser } from "./pkg/parla_transcribe.js";

export type Request =
  | { program: WebAssembly.Module; weights: Uint8Array; detector: Uint8Array }
  | { samples: Float32Array; language: string };

/** What crates/parla-transcribe gives. */
export interface Found {
  text: string;
  start: number;
  end: number;
  probability: number;
}

/** Of a request with samples: `time` any number of times, then one of the others. */
export type Reply =
  | { time: number }
  | { words: Found[] }
  /** A bug, or no more memory: this worker is of no further use. */
  | { crash: string };

let recogniser: Recogniser;
const reply = (message: Reply) => self.postMessage(message);

self.onmessage = ({ data }: MessageEvent<Request>) => {
  try {
    if ("program" in data) {
      initSync({ module: data.program });
      recogniser = new Recogniser(data.weights, data.detector);
    } else {
      reply({ words: recogniser.transcribe(data.samples, data.language, (time: number) => reply({ time })) as Found[] });
    }
  } catch (e) {
    reply({ crash: String(e) });
  }
};
