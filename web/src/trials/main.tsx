import { createRoot } from "react-dom/client";
import { messageOf } from "../engine-instance";
import { startOffline } from "../offline/register";
import { App } from "./App";
import { createTrialsEngine } from "./engine/client";
import { start } from "./session";
import { setLastOpen } from "./storage";
import "../styles.css";
import "./trials.css";

const root = document.getElementById("root")!;
createRoot(root, {
  onUncaughtError(e) {
    console.error(e);
    // Otherwise the page would open the same session and fail again.
    setLastOpen(null);
    root.textContent = `The page failed: ${messageOf(e)} Reload it to go on; your decisions are kept.`;
  },
}).render(<App />);
void start(createTrialsEngine(), new URL("samples/session.zip", document.baseURI).href);
void startOffline();
