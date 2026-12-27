// Which labels of a tier are vowels, in IPA, ARPAbet or X-SAMPA, and which of them are the same vowel.

const ARPABET = new Set("aa ae ah ao aw ax axr ay eh er ey ih ix iy ow oy uh uw ux".split(" "));
/** Only in ARPAbet; one of them settles what the tier is written in. "y" and "w" are consonants there, unlike in IPA. */
const ARPABET_ONLY = new Set("aa ae ah ao aw axr ay eh er ey ih iy ow oy uh uw dh hh jh ng sh th zh".split(" "));

const IPA = "iyɨʉɯuɪʏʊeøɘɵɤoəɛœɜɞʌɔæɐaɶɑɒɝɚᵻᵿ";
const SAMPA = "iyIYeE29&aAQOVo7Uu1M}@{368";
/** Length, nasality, rhoticity, syllabicity and other additions to a vowel. */
const ADDITIONS = "ːˑ˞ʰʲʷˤ:~";

/** The label without what does not change the vowel: stress marks and digits, brackets, spaces. */
export function vowelName(label: string): string {
  const bare = label.trim().replace(/^[/[]|[/\]]$/g, "").replace(/[ˈˌ'"%]/g, "");
  return /^[A-Za-z]{2,3}[0-2]$/.test(bare) ? bare.slice(0, -1) : bare;
}

function phonetic(name: string): boolean {
  // Diacritics of Unicode are characters of their own after this.
  const symbols = [...name.normalize("NFD")].filter((c) => !ADDITIONS.includes(c) && !/\p{M}/u.test(c));
  // More than three vowel symbols in a row are a word.
  if (symbols.length === 0 || symbols.length > 3) return false;
  return [IPA, SAMPA].some((set) => symbols.every((c) => set.includes(c)));
}

/** The vowels among the labels of a tier, by `vowelName`. */
export function vowelsAmong(labels: Iterable<string>): Set<string> {
  const names = new Set([...labels].map(vowelName).filter(Boolean));
  const arpabet = [...names].some((n) => ARPABET_ONLY.has(n.toLowerCase()));
  return new Set([...names].filter((n) => (arpabet ? ARPABET.has(n.toLowerCase()) : phonetic(n))));
}

/** The tier whose labels are vowels to the greatest part, and most often; -1 if none has any. */
export function vowelTier(tiers: string[][]): number {
  let best = -1;
  let most = 0;
  tiers.forEach((labels, i) => {
    const filled = labels.filter((l) => l.trim());
    const vowels = vowelsAmong(filled);
    const count = filled.filter((l) => vowels.has(vowelName(l))).length;
    // In a tier of words, "a" and "I" look like vowels, but other labels are long.
    const words = filled.some((l) => vowelName(l).length > 3);
    const score = filled.length ? (count / filled.length) * (words ? 0.3 : 1) + Math.min(count, 1000) * 1e-6 : 0;
    if (count && score > most) [best, most] = [i, score];
  });
  return best;
}
