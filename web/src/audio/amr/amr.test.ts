import { expect, test } from "bun:test";
import { amrFrames, decodeAmr } from ".";

const recordings = `${import.meta.dir}/../../../e2e/recordings`;
const file = async (name: string) => new Uint8Array(await Bun.file(`${recordings}/${name}`).arrayBuffer());
const module = async () => new WebAssembly.Module(await Bun.file(`${import.meta.dir}/pkg/amr.wasm`).bytes());

test("AMR as an Android recorder writes it, in its own file and in 3GP and M4A", async () => {
  for (const [name, wide, seconds] of [["android.amr", false, 8.96], ["android.awb", true, 8.96], ["android-nb.3gp", false, 8.96], ["android-wb.3gp", true, 8.96], ["android-nb.m4a", false, 8.96], ["android-wb.m4a", true, 8.96]] as const) {
    const frames = amrFrames(await file(name))!;
    expect([name, frames.wide]).toEqual([name, wide]);
    const sound = decodeAmr(await module(), frames)!;
    expect(sound.sampleRate).toBe(wide ? 16000 : 8000);
    expect(Math.abs(sound.channels[0]!.length / sound.sampleRate - seconds)).toBeLessThan(0.1);
  }
});

test("other files have none, and damaged ones do no harm", async () => {
  const decoder = await module();
  expect(amrFrames(await file("phone.m4a"))).toBeNull();
  expect(amrFrames(new Uint8Array(3))).toBeNull();
  const whole = await file("android-nb.3gp");
  for (let n = 0; n < whole.length; n += 97) amrFrames(whole.slice(0, n));
  for (let i = 0; i < 400; i++) {
    const broken = whole.slice();
    for (let k = 0; k < 8; k++) broken[(i * 7919 + k * 104729) % broken.length] = (i * 31 + k * 17) & 255;
    const frames = amrFrames(broken);
    if (frames) {
      expect(frames.bytes.length).toBeLessThanOrEqual(whole.length * 2);
      decodeAmr(decoder, frames);
    }
  }
});
