// The symbols of the International Phonetic Alphabet (chart of 2020), in rows for clicking.

export interface Row {
  label: string;
  symbols: [symbol: string, name: string][];
}

/** "p voiceless bilabial, b voiced bilabial": the symbol, then its name. */
const row = (label: string, list: string, kind = ""): Row => ({
  label,
  symbols: list.split(", ").map((entry) => {
    const [symbol, ...name] = entry.trim().split(" ");
    return [symbol!, `${name.join(" ")}${kind && ` ${kind}`}`];
  }),
});

export const CHART: { heading: string; rows: Row[] }[] = [
  {
    heading: "Consonants",
    rows: [
      row("Plosive", "p voiceless bilabial, b voiced bilabial, t voiceless alveolar, d voiced alveolar, ʈ voiceless retroflex, ɖ voiced retroflex, c voiceless palatal, ɟ voiced palatal, k voiceless velar, ɡ voiced velar, q voiceless uvular, ɢ voiced uvular, ʔ glottal, ʡ epiglottal", "plosive"),
      row("Nasal", "m bilabial, ɱ labiodental, n alveolar, ɳ retroflex, ɲ palatal, ŋ velar, ɴ uvular", "nasal"),
      row("Trill, tap", "ʙ bilabial trill, r alveolar trill, ʀ uvular trill, ⱱ labiodental flap, ɾ alveolar tap, ɽ retroflex flap, ɺ alveolar lateral flap"),
      row("Fricative", "ɸ voiceless bilabial, β voiced bilabial, f voiceless labiodental, v voiced labiodental, θ voiceless dental, ð voiced dental, s voiceless alveolar, z voiced alveolar, ʃ voiceless postalveolar, ʒ voiced postalveolar, ʂ voiceless retroflex, ʐ voiced retroflex, ɕ voiceless alveolo-palatal, ʑ voiced alveolo-palatal, ç voiceless palatal, ʝ voiced palatal, x voiceless velar, ɣ voiced velar, χ voiceless uvular, ʁ voiced uvular, ħ voiceless pharyngeal, ʕ voiced pharyngeal, ʜ voiceless epiglottal, ʢ voiced epiglottal, h voiceless glottal, ɦ voiced glottal, ɧ simultaneous ʃ and x, ɬ voiceless alveolar lateral, ɮ voiced alveolar lateral", "fricative"),
      row("Approximant", "ʋ labiodental, ɹ alveolar, ɻ retroflex, j palatal, ɰ velar, w voiced labial-velar, ʍ voiceless labial-velar, ɥ labial-palatal, l alveolar lateral, ɭ retroflex lateral, ʎ palatal lateral, ʟ velar lateral, ɫ velarised alveolar lateral", "approximant"),
      row("Implosive", "ɓ bilabial, ɗ alveolar, ʄ palatal, ɠ velar, ʛ uvular", "implosive"),
      row("Click", "ʘ bilabial, ǀ dental, ǃ postalveolar, ǂ palatoalveolar, ǁ alveolar lateral", "click"),
    ],
  },
  {
    heading: "Vowels",
    rows: [
      row("Close", "i close front unrounded, y close front rounded, ɨ close central unrounded, ʉ close central rounded, ɯ close back unrounded, u close back rounded, ɪ near-close near-front unrounded, ʏ near-close near-front rounded, ʊ near-close near-back rounded", "vowel"),
      row("Mid", "e close-mid front unrounded, ø close-mid front rounded, ɘ close-mid central unrounded, ɵ close-mid central rounded, ɤ close-mid back unrounded, o close-mid back rounded, ə mid central, ɛ open-mid front unrounded, œ open-mid front rounded, ɜ open-mid central unrounded, ɞ open-mid central rounded, ʌ open-mid back unrounded, ɔ open-mid back rounded, ɚ rhotacised mid central, ɝ rhotacised open-mid central", "vowel"),
      row("Open", "æ near-open front unrounded, ɐ near-open central, a open front unrounded, ɶ open front rounded, ɑ open back unrounded, ɒ open back rounded", "vowel"),
    ],
  },
  {
    heading: "Marks",
    rows: [
      row("Suprasegmental", "ˈ primary stress, ˌ secondary stress, ː long, ˑ half-long, ̆ extra-short, . syllable break, | minor group, ‖ major group, ‿ linking"),
      row("Tone", "̋ extra high tone, ́ high tone, ̄ mid tone, ̀ low tone, ̏ extra low tone, ̌ rising tone, ̂ falling tone, ˥ extra high tone letter, ˦ high tone letter, ˧ mid tone letter, ˨ low tone letter, ˩ extra low tone letter, ꜛ upstep, ꜜ downstep, ↗ global rise, ↘ global fall"),
      row("Above, below", "̥ voiceless, ̊ voiceless (above), ̬ voiced, ̹ more rounded, ̜ less rounded, ̟ advanced, ̠ retracted, ̈ centralised, ̽ mid-centralised, ̩ syllabic, ̯ non-syllabic, ̤ breathy voiced, ̰ creaky voiced, ̼ linguolabial, ̴ velarised or pharyngealised, ̝ raised, ̞ lowered, ̘ advanced tongue root, ̙ retracted tongue root, ̪ dental, ̺ apical, ̻ laminal, ̃ nasalised, ̚ no audible release, ͡ tie bar"),
      row("Beside", "ʰ aspirated, ʱ breathy aspirated, ʷ labialised, ʲ palatalised, ˠ velarised, ˤ pharyngealised, ˞ rhoticity, ⁿ nasal release, ˡ lateral release, ʼ ejective"),
    ],
  },
];

/** A mark that joins the letter before it, which needs something to stand on. */
export const isCombining = (symbol: string): boolean => /^\p{M}$/u.test(symbol);
