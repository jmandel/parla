/** Makes the site work offline. An update that was fetched during an earlier visit is used from the start of this one. */
export async function startOffline(): Promise<void> {
  if (process.env.NODE_ENV !== "production" || !("serviceWorker" in navigator)) return;
  try {
    const registration = await navigator.serviceWorker.getRegistration();
    if (registration?.waiting) {
      navigator.serviceWorker.addEventListener("controllerchange", () => location.reload(), { once: true });
      registration.waiting.postMessage("take over");
      // Nothing is open yet, so the reload loses nothing. If the worker does not answer, go on with the old version.
      await new Promise((r) => setTimeout(r, 1000));
    }
    const register = () => navigator.serviceWorker.register("./service-worker.js").catch(() => {});
    if (document.readyState === "complete") void register();
    else addEventListener("load", register);
  } catch {
    // Without service workers the site needs a connection; everything else works.
  }
}
