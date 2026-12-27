// A zip from an address.
import { FolderError } from "./types";

/** The address in "#session=<address>", or null. Only https; http only for this computer itself, for development. */
export function sessionAddress(hash: string): URL | null {
  const m = /^#session=(.+)$/.exec(hash);
  if (!m) return null;
  let url: URL;
  try {
    url = new URL(decodeURIComponent(m[1]!));
  } catch {
    throw new FolderError("The address after #session= cannot be read.");
  }
  const own = url.protocol === "http:" && /^(localhost|127\.0\.0\.1)$/.test(url.hostname);
  if (url.protocol !== "https:" && !own) throw new FolderError("Sessions are opened from https addresses only.");
  if (url.username || url.password) throw new FolderError("The address contains a user name or password; that is not supported.");
  return url;
}

const MOST = 2 * 2 ** 30;

/** Downloads a file without cookies. `onProgress` gets bytes, and their total if the server says it. */
export async function download(address: string, onProgress: (got: number, total: number | null) => void, signal?: AbortSignal): Promise<Blob> {
  const { host } = new URL(address, location.href);
  let answer: Response;
  try {
    answer = await fetch(address, { credentials: "omit", referrerPolicy: "no-referrer", signal });
  } catch (e) {
    if (signal?.aborted) throw e;
    if (host === location.host) throw new FolderError("The file could not be loaded. Check the connection.");
    throw new FolderError(`${host} cannot be reached, or it does not let other sites read this file (CORS). Download it yourself and open it from disk.`);
  }
  if (!answer.ok) throw new FolderError(`${host} answers ${answer.status}${answer.status === 404 ? ": there is no such file" : ""}.`);
  // With compression in transit the stated length is not that of the bytes that arrive.
  const stated = answer.headers.get("content-encoding") ? NaN : Number(answer.headers.get("content-length") ?? NaN);
  const total = stated > 0 ? stated : null;
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let got = 0;
  const reader = answer.body!.getReader();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      parts.push(value);
      got += value.length;
      if (got > MOST) throw new FolderError("This file is larger than 2 GB. Download it yourself and open it from disk.");
      onProgress(got, total);
    }
  } catch (e) {
    void reader.cancel().catch(() => {});
    if (e instanceof FolderError || signal?.aborted) throw e;
    throw new FolderError(`The connection to ${host} broke off. Try again.`);
  }
  if (total !== null && got < total) throw new FolderError(`The connection to ${host} broke off. Try again.`);
  return new Blob(parts, { type: "application/zip" });
}
