// Gives a test page the engine of the Trials page, and a folder read from the server.
import type { SessionFolder } from "../../src/files/types";
import { createTrialsEngine } from "../../src/trials/engine/client";

/** `list` is a JSON file with the paths and sizes; the files are beside it. */
async function serverFolder(address: string): Promise<SessionFolder> {
  const list = (await (await fetch(`${address}/list.json`)).json()) as { path: string; size: number }[];
  return {
    name: address.split("/").pop()!,
    source: "files",
    list: async () => list,
    read: async (path, range) => {
      const blob = await (await fetch(`${address}/${path}`)).blob();
      return range ? blob.slice(range.from, range.to) : blob;
    },
    write: null,
  };
}

Object.assign(globalThis, { createTrialsEngine, serverFolder });
