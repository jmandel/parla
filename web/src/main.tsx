import { createRoot } from "react-dom/client";
import { startAnalyses } from "./analyses";
import { drawn } from "./draw/marks";
import { messageOf } from "./engine-instance";
import { startOffline } from "./offline/register";
import { crashed } from "./opening";
import { store } from "./store";
import { App } from "./ui/App";
import "./styles.css";

startAnalyses();
const root = document.getElementById("root")!;
createRoot(root, {
  onUncaughtError(e) {
    console.error(e);
    crashed(store.get().recording?.key);
    root.textContent = `The page failed: ${messageOf(e)} Reload it to go on.`;
  },
}).render(<App />);
/** Without a recording a newer version comes at once; otherwise somebody may be in the middle of something. */
void startOffline(() => {
  const { recording, microphone, busy, mode } = store.get();
  if (!recording && !microphone && !busy && mode === "analyze") location.reload();
  else store.set({ notice: "A new version of Parla is there. Reload the page to use it; your work is kept.", offerUndo: false });
});
requestAnimationFrame(() => drawn("app", 0));
