import { afterEach, expect, test } from "bun:test";
import type { Doc } from "./doc/doc";
import { type StoredWork, forgetLimit, saveWork } from "./storage";

afterEach(forgetLimit);
const doc = (n: number) => ({ dynamicRange: n }) as Doc;
const work = (past: number): StoredWork => ({ key: "k", name: "n", opened: 0, duration: 1, view: { duration: 1, from: 0, to: 1 }, selection: null, doc: doc(-1), past: Array.from({ length: past }, (_, i) => doc(i)) });
/** A browser with room for so many older versions. */
const room = (most: number, log: number[] = []) => async (w: StoredWork) => {
  log.push(w.past!.length);
  if (w.past!.length > most) throw new DOMException("full", "QuotaExceededError");
  return w;
};

test("the last 100 versions are saved", async () => {
  const saved: StoredWork[] = [];
  await saveWork(work(130), undefined, async (w) => saved.push(w));
  expect(saved[0]!.past!.map((d) => d.dynamicRange)).toEqual(Array.from({ length: 100 }, (_, i) => i + 30));
  expect(saved[0]!.doc).toEqual(doc(-1));
});

test("when the browser is full, the oldest go first, it is said once, and the document is saved", async () => {
  const log: number[] = [];
  let said = 0;
  await saveWork(work(100), () => said++, room(20, log));
  expect(log).toEqual([100, 50, 25, 12]);
  await saveWork(work(100), () => said++, room(5, log));
  expect(log.slice(4)).toEqual([12, 6, 3]);
  expect(said).toBe(1);
  await saveWork(work(100), () => said++, room(0, log));
  expect(log.at(-1)).toBe(0);
});

test("other failures, and no room for the document itself, are errors", async () => {
  expect(await saveWork(work(3), undefined, async () => Promise.reject(new Error("broken"))).catch((e) => e.message)).toBe("broken");
  expect(await saveWork(work(3), undefined, room(-1)).catch((e) => e.name)).toBe("QuotaExceededError");
});
