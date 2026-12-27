import { openFiles, report } from "../actions";

export const AUDIO = "audio/*,.wav,.aif,.aiff,.flac,.mp3,.ogg,.opus,.m4a,.aac,.webm,.3gp,.amr,.awb";
export const GRID = ".TextGrid,.textgrid";

export function pick(accept: string, multiple: boolean, use: (files: File[]) => void): void {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = accept;
  input.multiple = multiple;
  input.onchange = () => input.files?.length && use([...input.files]);
  input.click();
}

export const openPicker = () => pick(`${AUDIO},${GRID}`, true, (f) => void openFiles(f));
export const openTextGridPicker = () => pick(GRID, false, (f) => void openFiles(f));

export function save(data: BlobPart, type: string, name: string): void {
  const url = URL.createObjectURL(new Blob([data], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** Runs an export and shows why it failed. */
export const attempt = (f: () => Promise<void> | void) => void Promise.resolve().then(f).catch(report);
