// Messages between client.ts and worker.ts. The client sends one call at a time to each worker.

/** What the worker reads itself, so that only the parts it needs are in memory. */
export interface OpenFiles {
  experiment?: Blob;
  parameters?: Blob;
  simulation?: Blob;
  data?: Blob;
  recordings: [trial: number, name: string, file: Blob][];
  trials: [trial: number, file: Blob][];
  grids: [trial: number, file: Blob][];
  tables: Blob[];
}

export interface Request {
  /** Where the wasm file is; used by the first call. */
  wasm: string;
  /** Methods of the wasm classes Desk and Bench, and those of worker.ts itself. */
  target: "desk" | "bench" | "worker";
  method: string;
  args: unknown[];
}

export type Reply =
  | { value: unknown }
  /** Meant for the user; the worker is fine. */
  | { error: string }
  /** The worker cannot go on. */
  | { crash: string }
  | { unavailable: string }
  /** While a session is opened, before the reply. */
  | { recording: { trial: number; expected: number; samples: Float64Array; rate: number } }
  | { settings: { settings: unknown; stimulus: number | null } }
  | { read: number };
