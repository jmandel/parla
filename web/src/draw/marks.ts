// Notes in the browser's performance record when something is first drawn for a recording; e2e/speed.ts reads them.
const noted = new Map<string, number>();

export function drawn(what: string, recording: number): void {
  if (noted.get(what) === recording) return;
  noted.set(what, recording);
  performance.mark(`drawn ${what}`);
}
