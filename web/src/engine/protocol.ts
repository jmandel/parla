// Messages between host.ts and worker.ts. A host sends one call at a time.

/** Methods of the wasm Engine (crates/parla-wasm). */
export type Method =
  | "defaults"
  | "open"
  | "openSamples"
  | "openExact"
  | "close"
  | "peaks"
  | "samples"
  | "spectrogramPlan"
  | "spectrogramJob"
  | "spectrogramPart"
  | "start"
  | "job"
  | "finish"
  | "forget"
  | "compute"
  | "pitch"
  | "editedPitch"
  | "pitchCandidates"
  | "changePitch"
  | "fitPitchEdits"
  | "writePitch"
  | "pulses"
  | "changePulses"
  | "fitPulseEdits"
  | "formants"
  | "ceilings"
  | "intensity"
  | "spectrum"
  | "ltas"
  | "measureQuickly"
  | "resynthesise"
  | "pitchPoints"
  | "simplifyPoints"
  | "encodeWav"
  | "vowels"
  | "vowelSound"
  | "vowelRecording"
  | "changeVowelPath"
  | "formantGrid"
  | "voiceSource"
  | "vocalTract"
  | "shiftFormant"
  | "changeFormants"
  | "edit"
  | "editedInfo"
  | "exactSamples"
  | "openEdited"
  | "oneChannel"
  | "nearestZeroCrossings"
  | "followEdit"
  | "followTimes"
  | "textGridPart"
  | "movedFormants"
  | "summariseVowels"
  | "toScale"
  | "fromScale"
  | "parseTextGrid"
  | "writeTextGrid"
  | "silences"
  | "speechActivity"
  | "measureMore"
  | "nearestPeak"
  | "voicedLtas"
  | "harmonicLtas"
  | "trendLine"
  | "auditorySpectrogram"
  | "mfcc"
  | "alignJob"
  | "transcribeJob"
  | "memory"
  | "panic";

export interface Request {
  /** The compiled engine. */
  engine: WebAssembly.Module;
  /** The compiled decoders, for opening a file that needs them. */
  decoders?: WebAssembly.Module;
  method: Method;
  args: unknown[];
}

export type Reply =
  /** `ms` is the time that the call took in the worker. */
  | { value: unknown; ms: number }
  /** Meant for the user; the engine is fine. */
  | { error: string }
  /** The engine stopped (a bug, or no more memory) and this worker is of no further use. */
  | { crash: string }
  | { unavailable: string };
