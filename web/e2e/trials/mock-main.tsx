import { createRoot } from "react-dom/client";
import { App } from "../../src/trials/App";
import { start } from "../../src/trials/session";
import { mockEngine } from "./mock-engine";
import "../../src/styles.css";
import "../../src/trials/trials.css";

createRoot(document.getElementById("root")!).render(<App />);
void start(mockEngine(), new URL("example-session.zip", document.baseURI).href);
