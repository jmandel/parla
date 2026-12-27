// Remembers which recording was being opened when the page crashed, so that the next visit does not open it by
// itself and crash again. A mark is set before opening and taken away once the recording is shown and measured.

const MARK = "praatrs-opening";
/** This page set the mark, and it may still crash. */
let mine = false;

function write(key: string | null): void {
  try {
    if (key) localStorage.setItem(MARK, key);
    else localStorage.removeItem(MARK);
  } catch {
    // Without storage no recording is opened by itself either.
  }
}

export function opening(key: string): void {
  mine = true;
  write(key);
}

export function opened(): void {
  if (mine) write(null);
  mine = false;
}

/** The page failed with this recording open. */
export function crashed(key: string | undefined): void {
  mine = false;
  if (key) write(key);
}

/** The recording that was open or being opened at the last crash. It stays marked until another one opens. */
export function lastCrash(): string | null {
  try {
    return localStorage.getItem(MARK);
  } catch {
    return null;
  }
}

// Leaving the page while a recording opens is not a crash. After a crash this does not run.
globalThis.addEventListener?.("pagehide", opened);
