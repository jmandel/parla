import { createEngine } from "./engine/client";
import type { Engine } from "./engine/types";

/** The app's engine. Drawing and playback do not wait for analyses. */
export const engine: Engine = createEngine();

export const messageOf = (e: unknown) => (e instanceof Error ? e.message : String(e));
