// Gives a test page the engine and what belongs to aligning a text.
import { createEngine } from "../src/engine/client";
import { alignDownload } from "../src/engine/align";
import { startOffline } from "../src/offline/register";

Object.assign(globalThis, { engine: createEngine(), alignDownload });
void startOffline();
