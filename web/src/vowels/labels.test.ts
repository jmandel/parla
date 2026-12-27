import { expect, test } from "bun:test";
import { vowelName, vowelTier, vowelsAmong } from "./labels";

const among = (...labels: string[]) => [...vowelsAmong(labels)].sort();

test("ARPAbet: with stress digits, in either case, and without the consonants that look like vowels", () => {
  expect(among("DH", "EY1", "W", "ER0", "Y", "UW1", "S")).toEqual(["ER", "EY", "UW"]);
  expect(among("sh", "ao", "r", "y", "ih")).toEqual(["ao", "ih"]);
  expect(vowelName("IY1")).toBe("IY");
});

test("IPA: length, nasality, stress and diphthongs", () => {
  expect(among("iː", "ˈɑ", "n", "ɛ̃", "aɪ", "ʃ", "[ʊ]", "ə")).toEqual(["aɪ", "iː", "ɑ", "ɛ̃", "ə", "ʊ"].sort());
  expect(vowelName("ˈɑ")).toBe("ɑ");
  expect(among("y", "ø", "t")).toEqual(["y", "ø"]);
});

test("X-SAMPA: schwa, digits and braces", () => {
  expect(among("@", "2:", "{", "S", "N", "9", "aI", "E~")).toEqual(["2:", "9", "@", "E~", "aI", "{"].sort());
});

test("words are not vowels, unless they are written like one", () => {
  expect(among("They", "were", "following", "shore", "")).toEqual([]);
});

test("the tier of vowels is preferred to phones, and phones to words", () => {
  const words = ["a", "lake", "of", "I"];
  const phones = ["dh", "ey", "w", "er"];
  const vowels = ["ey", "er"];
  expect(vowelTier([words, phones, vowels])).toBe(2);
  expect(vowelTier([words, phones])).toBe(1);
  expect(vowelTier([["lake"], ["", " "]])).toBe(-1);
  expect(vowelTier([])).toBe(-1);
});
