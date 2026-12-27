import { expect, test } from "bun:test";
import { PUBLISHED, type PublishedVowel } from "./published";

const mean = (rows: PublishedVowel[], key: "f0" | "f1" | "f2" | "duration") => {
  const values = rows.map((r) => r[key]).filter((v) => v !== null);
  return values.reduce((a, b) => a + b, 0) / values.length;
};

test("every table has the vowels and speakers of its description", async () => {
  const sizes: Record<string, [rows: number, vowels: number, speakers: number]> = {
    "peterson-barney-1952": [1520, 10, 76],
    "hillenbrand-1995": [1668, 12, 139],
    "pols-van-nierop-1973": [900, 12, 75],
    "weenink-1985": [360, 12, 30],
  };
  expect(PUBLISHED.map((t) => t.id).toSorted()).toEqual(Object.keys(sizes).toSorted());
  for (const table of PUBLISHED) {
    const rows = await table.load();
    const [count, vowels, speakers] = sizes[table.id]!;
    expect(rows).toHaveLength(count);
    expect(new Set(rows.map((r) => r.vowel)).size).toBe(vowels);
    expect(new Set(rows.map((r) => r.ipa)).size).toBe(vowels);
    expect(new Set(rows.map((r) => r.speaker)).size).toBe(speakers);
    expect(new Set(rows.map((r) => r.group))).toEqual(new Set(table.groups));
    expect(rows.every((r) => !r.ipa.includes("\\"))).toBe(true);
  }
});

test("pitch and duration of Hillenbrand and others are put right", async () => {
  const rows = await PUBLISHED.find((t) => t.id === "hillenbrand-1995")!.load();
  const men = rows.filter((r) => r.group === "men");
  expect(mean(men, "f0")).toBeWithin(120, 145);
  expect(mean(men, "duration")).toBeWithin(0.2, 0.3);
  expect(rows[0]).toMatchObject({ vowel: "ae", ipa: "æ", f0: 238, duration: 0.257, f1: 630, f2: 2423, f3: 3166 });
});
