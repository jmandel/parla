/** Whether this page is of the version that the worker has. Its scripts are named by their content. */
function current(worker: ServiceWorker): Promise<boolean> {
  const has = [...document.scripts].map((s) => s.src).filter((src) => src.startsWith(location.origin));
  return new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = (e) => resolve(e.data);
    worker.postMessage({ has }, [port2]);
  });
}

/**
 * Makes the site work offline, and keeps it up to date. A visit starts with the newest version if there is a connection (see service-worker.js).
 * A page that stays open looks for a newer one whenever somebody comes back to it; then `outdated` is called.
 */
export async function startOffline(outdated: () => void = () => {}): Promise<void> {
  if (process.env.NODE_ENV !== "production" || !("serviceWorker" in navigator)) return;
  try {
    const watch = (worker: ServiceWorker | null) => {
      // The first worker has no page of an older version to tell.
      const update = !!navigator.serviceWorker.controller;
      const settled = async () => {
        if (worker?.state === "installed") worker.postMessage("take over");
        // Not before it has taken over: a reload in the middle of that can leave the page hanging.
        if (worker?.state === "activated" && update && !(await current(worker))) outdated();
      };
      worker?.addEventListener("statechange", () => void settled());
      void settled();
    };
    const register = async () => {
      const registration = await navigator.serviceWorker.register("./service-worker.js").catch(() => null);
      if (!registration) return;
      registration.addEventListener("updatefound", () => watch(registration.installing));
      watch(registration.waiting ?? registration.installing);
      document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && void registration.update().catch(() => {}));
    };
    if (document.readyState === "complete") void register();
    else addEventListener("load", () => void register());
  } catch {
    // Without service workers the site needs a connection; everything else works.
  }
}
