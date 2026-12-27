// Keeps the whole site for use without a connection. `FILES` is filled in by the build: the hash of each file.
// Files are kept under their hash, so an update fetches only what changed. A page comes from the server if there is a
// connection, so that a correction is there at once. It names its scripts by their content, so it never gets those of another
// version. The files of the version before are kept too, for pages that are still open.
const FILES = /* the build puts the list here */ {};

/** Not fetched before someone uses what needs them: then the page sends them here (see src/engine/align/index.ts). */
const onDemand = (path) => path.endsWith(".gz");

const CACHE = "parla";
const LIST = "list-of-files";
const at = (path) => new URL(path, self.registration.scope).href;
const hashOf = async (bytes) =>
  Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)), (b) => b.toString(16).padStart(2, "0")).join("");
const key = (path, hash = FILES[path]) => `${at(path)}?${hash}`;

async function install() {
  const cache = await caches.open(CACHE);
  await Promise.all(
    Object.keys(FILES).filter((path) => !onDemand(path)).map(async (path) => {
      if (await cache.match(key(path))) return;
      const response = await fetch(at(path), { cache: "no-cache" });
      if (!response.ok) throw new Error(`${path}: ${response.status}`);
      // While an update is being published, the server may still give the old file. Then the next visit tries again.
      if ((await hashOf(await response.clone().arrayBuffer())) !== FILES[path]) throw new Error(`${path} is of another version.`);
      await cache.put(key(path), response);
    }),
  );
}

/** Keeps a file that a page has loaded, if it is of this version. */
async function keep(url, content) {
  const path = url.slice(self.registration.scope.length);
  if (!FILES[path] || (await hashOf(await content.arrayBuffer())) !== FILES[path]) return;
  await (await caches.open(CACHE)).put(key(path), new Response(content));
}

/** Drops files that neither this version nor the one before needs; a page of the old version may still be open. */
async function activate() {
  const cache = await caches.open(CACHE);
  const before = await (await cache.match(at(LIST)))?.json();
  const keep = new Set([at(LIST)]);
  for (const files of [FILES, before?.current ?? {}]) for (const path in files) keep.add(key(path, files[path]));
  await Promise.all((await cache.keys()).map((r) => keep.has(r.url) || cache.delete(r)));
  await cache.put(at(LIST), new Response(JSON.stringify({ current: FILES })));
  await self.clients.claim();
}

/** A page has to appear, also where the connection is there but answers nothing, in ms. */
const PATIENCE = 3000;

/** The newest page, or undefined without a connection. */
async function newest(request) {
  const response = fetch(request.url, { cache: "no-cache", credentials: "same-origin" }).then((r) => (r.ok ? r : undefined), () => undefined);
  return Promise.race([response, new Promise((r) => setTimeout(r, PATIENCE))]);
}

async function answer(request) {
  if (request.mode === "navigate") {
    const page = await newest(request);
    if (page) return page;
  }
  const url = new URL(request.url);
  const path = url.href.slice(self.registration.scope.length).replace(/[?#].*/, "") || "index.html";
  const cache = await caches.open(CACHE);
  const known = FILES[path] ? await cache.match(key(path)) : await cache.match(at(path), { ignoreSearch: true });
  return known ?? fetch(request);
}

self.addEventListener("install", (e) => e.waitUntil(install()));
self.addEventListener("activate", (e) => e.waitUntil(activate()));
self.addEventListener("message", (e) => {
  if (e.data === "take over") self.skipWaiting();
  else if (e.data.keep) e.waitUntil(keep(e.data.keep, e.data.content));
  // A page asks whether it is of this version.
  else if (e.data.has) e.ports[0].postMessage(e.data.has.every((url) => FILES[url.slice(self.registration.scope.length)]));
});
self.addEventListener("fetch", (e) => {
  if (e.request.method === "GET" && e.request.url.startsWith(self.registration.scope)) e.respondWith(answer(e.request));
});
