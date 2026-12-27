/** What this tab holds: its name, and how to give it back. */
let held: { name: string; release: () => Promise<unknown> } | undefined;

/**
 * Marks something as open in this tab, instead of what was marked before. False if another tab has it open: both would
 * save their work in the same place, and the last one to save would win.
 */
export async function claim(name: string): Promise<boolean> {
  if (!navigator.locks || held?.name === name) return true;
  const before = held;
  held = undefined;
  await before?.release();
  return new Promise((resolve) => {
    const request = navigator.locks
      .request(`praatrs ${name}`, { ifAvailable: true }, (lock) => {
        if (!lock) return resolve(false);
        return new Promise<void>((done) => {
          held = { name, release: () => (done(), request) };
          resolve(true);
        });
      })
      .catch(() => resolve(true));
  });
}
