// Records the microphone as unprocessed samples. They are collected outside the page's own thread, so that
// nothing the page does can lose any: blocks wait in the message queue while the page is busy.

/** Samples per message: about 40 ms. */
const BLOCK = 2048;

/** Collects samples into blocks. Shared by both ways of reading the microphone below. */
const PACKER = `class Packer {
  constructor(port) {
    this.port = port;
    this.block = new Float32Array(${BLOCK});
    this.filled = 0;
  }
  add(samples) {
    for (let at = 0; at < samples.length; ) {
      const n = Math.min(samples.length - at, ${BLOCK} - this.filled);
      this.block.set(samples.subarray(at, at + n), this.filled);
      at += n;
      this.filled += n;
      if (this.filled === ${BLOCK}) {
        this.port.postMessage(this.block, [this.block.buffer]);
        this.block = new Float32Array(${BLOCK});
        this.filled = 0;
      }
    }
  }
  finish() {
    this.port.postMessage(this.block.slice(0, this.filled));
    this.port.postMessage(null);
  }
}`;

/** Reads the track itself. Chrome's Web Audio replaces 10 ms by silence now and then; this does not. */
const WORKER = `${PACKER}
onmessage = async ({ data }) => {
  const packer = new Packer(self);
  const reader = data.getReader();
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    const samples = new Float32Array(value.numberOfFrames);
    const channel = new Float32Array(value.numberOfFrames);
    for (let c = 0; c < value.numberOfChannels; c++) {
      value.copyTo(channel, { planeIndex: c, format: "f32-planar" });
      for (let i = 0; i < samples.length; i++) samples[i] += channel[i] / value.numberOfChannels;
    }
    if (packer.rate === undefined) self.postMessage(packer.rate = value.sampleRate);
    value.close();
    packer.add(samples);
  }
  packer.finish();
};`;

/** For browsers without MediaStreamTrackProcessor. */
const WORKLET = `${PACKER}
registerProcessor("capture", class extends AudioWorkletProcessor {
  constructor() {
    super();
    this.packer = new Packer(this.port);
    this.port.onmessage = () => {
      this.closed = true;
      this.packer.finish();
    };
  }
  process([input]) {
    if (this.closed) return false;
    if (input[0]) this.packer.add(input[0]);
    return true;
  }
});`;

interface Capture {
  sampleRate: number;
  /** Sends the rest and then `null`. */
  finish: () => void;
  close: () => void;
}
type Receive = (message: Float32Array | null) => void;

const script = (code: string) => URL.createObjectURL(new Blob([code], { type: "text/javascript" }));

declare const MediaStreamTrackProcessor: { new (init: { track: MediaStreamTrack; maxBufferSize: number }): { readable: ReadableStream } };

function readTrack(track: MediaStreamTrack, receive: Receive): Promise<Capture> {
  const url = script(WORKER);
  const worker = new Worker(url);
  // Up to five seconds may wait for the worker.
  const { readable } = new MediaStreamTrackProcessor({ track, maxBufferSize: 500 });
  worker.postMessage(readable, [readable as unknown as Transferable]);
  const close = () => {
    worker.terminate();
    URL.revokeObjectURL(url);
  };
  return new Promise((resolve, reject) => {
    worker.onerror = (e) => {
      close();
      reject(new Error(e.message));
    };
    worker.onmessage = ({ data }: MessageEvent<Float32Array | number | null>) => {
      if (typeof data === "number") resolve({ sampleRate: data, finish: () => track.stop(), close });
      else receive(data);
    };
  });
}

async function readGraph(stream: MediaStream, sampleRate: number | undefined, receive: Receive): Promise<Capture> {
  // At the rate of the microphone, so that the browser does not resample.
  const context = new AudioContext(sampleRate ? { sampleRate } : {});
  const url = script(WORKLET);
  try {
    await context.audioWorklet.addModule(url);
    const source = context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(context, "capture", { numberOfOutputs: 0, channelCount: 1, channelCountMode: "explicit" });
    node.port.onmessage = ({ data }) => receive(data);
    source.connect(node);
    await context.resume();
    return { sampleRate: context.sampleRate, finish: () => node.port.postMessage("finish"), close: () => void context.close() };
  } catch (e) {
    void context.close();
    throw e;
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** What browsers do to speech by default, and what it is called. All of it changes measurements. */
const PROCESSING = {
  echoCancellation: "echo cancellation",
  noiseSuppression: "noise suppression",
  autoGainControl: "automatic gain",
  voiceIsolation: "voice isolation",
} as const;

/** Blocks are packed into a Blob from this number on: the browser can keep Blobs outside memory. */
const PACK = 256;

export interface Input {
  id: string;
  label: string;
}

export interface Recorder {
  sampleRate: number;
  /** The processing that the browser did not turn off, in words. */
  processing: string[];
  /** The microphones to choose from, and the one in use. */
  inputs: Input[];
  input: string;
  finish(): Promise<{ samples: Float32Array; sampleRate: number }>;
  cancel(): void;
}

function explain(e: unknown): Error {
  const name = e instanceof DOMException ? e.name : "";
  if (name === "NotAllowedError") return new Error("The browser did not allow access to the microphone. Allow it in the settings of this page and try again.");
  if (name === "NotFoundError" || name === "OverconstrainedError") return new Error("No microphone was found.");
  if (name === "NotReadableError") return new Error("The microphone could not be used. It may be in use by another program.");
  return e instanceof Error ? e : new Error(String(e));
}

/** `onBlock` gets every block of samples as it arrives. */
export async function startRecording(input: string | null, onBlock: (samples: Float32Array) => void): Promise<Recorder> {
  if (!navigator.mediaDevices) throw new Error("This page cannot use the microphone because it was not loaded over a secure connection.");
  const wanted = { ...Object.fromEntries(Object.keys(PROCESSING).map((key) => [key, false])), channelCount: 1 };
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: input ? { ...wanted, deviceId: { ideal: input } } : wanted });
  } catch (e) {
    throw explain(e);
  }
  const release = () => stream.getTracks().forEach((t) => t.stop());
  try {
    const track = stream.getAudioTracks()[0]!;
    const settings = track.getSettings();
    const packed: Blob[] = [];
    let blocks: Float32Array[] = [];
    let finished: () => void = () => {};
    const receive: Receive = (block) => {
      if (!block) return finished();
      blocks.push(block);
      if (blocks.length === PACK) {
        packed.push(new Blob(blocks as Float32Array<ArrayBuffer>[]));
        blocks = [];
      }
      onBlock(block);
    };
    const capture =
      "MediaStreamTrackProcessor" in globalThis
        ? await readTrack(track, receive)
        : // Firefox refuses a rate that differs from the one it chose itself.
          await readGraph(stream, settings.sampleRate, receive).catch(() => readGraph(stream, undefined, receive));
    const close = () => {
      release();
      capture.close();
    };
    const inputs = (await navigator.mediaDevices.enumerateDevices())
      .filter((d) => d.kind === "audioinput" && d.deviceId)
      .map((d, i) => ({ id: d.deviceId, label: d.label || `Microphone ${i + 1}` }));
    return {
      sampleRate: capture.sampleRate,
      processing: Object.entries(PROCESSING).flatMap(([key, name]) => ((settings as Record<string, unknown>)[key] ? [name] : [])),
      inputs,
      input: settings.deviceId ?? "",
      async finish() {
        await new Promise<void>((done) => {
          finished = done;
          capture.finish();
        });
        close();
        const samples = new Float32Array(await new Blob([...packed, ...(blocks as Float32Array<ArrayBuffer>[])]).arrayBuffer());
        return { samples, sampleRate: capture.sampleRate };
      },
      cancel: close,
    };
  } catch (e) {
    release();
    throw explain(e);
  }
}
