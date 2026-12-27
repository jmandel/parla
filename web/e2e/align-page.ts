// Gives a test page the engine and what belongs to finding words and aligning them.
import { createEngine } from "../src/engine/client";
import { alignDownload } from "../src/engine/align";
import { transcribeDownload } from "../src/engine/transcribe";
import { startOffline } from "../src/offline/register";

Object.assign(globalThis, { engine: createEngine(), alignDownload, transcribeDownload });
void startOffline();
