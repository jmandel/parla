// The published vowels in web/vowels (see the README there), as the plane draws them.
import hillenbrand from "../../vowels/hillenbrand-1995.csv" with { type: "file" };
import petersonBarney from "../../vowels/peterson-barney-1952.csv" with { type: "file" };
import polsVanNierop from "../../vowels/pols-van-nierop-1973.csv" with { type: "file" };
import weenink from "../../vowels/weenink-1985.csv" with { type: "file" };

export type SpeakerGroup = "men" | "women" | "children";

export interface PublishedVowel {
  /** The authors' name, e.g. "iy". */
  vowel: string;
  /** In Unicode. */
  ipa: string;
  group: SpeakerGroup;
  speaker: string;
  /** Hz; null if it was not measured. */
  f0: number | null;
  f1: number | null;
  f2: number | null;
  f3: number | null;
  /** Seconds. */
  duration: number | null;
}

export interface PublishedTable {
  id: string;
  /** Short, for a menu. */
  name: string;
  language: "American English" | "Dutch";
  groups: SpeakerGroup[];
  description: string;
  source: string;
  load(): Promise<PublishedVowel[]>;
}

/** Praat's spelling of the symbols that occur in the tables. */
const SYMBOLS: Record<string, string> = {
  "\\ic": "ɪ",
  "\\ef": "ɛ",
  "\\ep": "ɛ",
  "\\ae": "æ",
  "\\as": "ɑ",
  "\\vt": "ʌ",
  "\\ct": "ɔ",
  "\\hs": "ʊ",
  "\\yc": "ʏ",
  "\\o/": "ø",
  "\\er\\hr": "ɝ",
};

export function parseTable(csv: string): PublishedVowel[] {
  const [header, ...lines] = csv.trim().split("\n");
  const names = header!.split(",");
  return lines.map((line) => {
    const cells = line.split(",");
    const text = (name: string) => cells[names.indexOf(name)];
    // In the tables, 0 means that there is no value.
    const value = (name: string) => Number(text(name)) || null;
    const type = text("Type") ?? (text("Sex") === "f" ? "w" : "m");
    // Praat 7.0.04 has these two exchanged: "f0" is the duration in ms, "dur" is Hz / 1000.
    const [duration, kilohertz] = [value("f0"), value("dur")];
    const exchanged = names.includes("dur");
    return {
      vowel: text("Vowel")!,
      ipa: SYMBOLS[text("IPA")!] ?? text("IPA")!,
      group: type === "m" ? "men" : type === "w" ? "women" : "children",
      // Where numbers start again for each group, the letters keep speakers apart.
      speaker: `${type}${text("Sex")}${text("Speaker")}`,
      f0: exchanged ? kilohertz && Math.round(kilohertz * 1000) : value("F0"),
      f1: value("F1"),
      f2: value("F2"),
      f3: value("F3"),
      duration: exchanged ? duration && duration / 1000 : null,
    };
  });
}

function loader(url: string): () => Promise<PublishedVowel[]> {
  let table: Promise<PublishedVowel[]> | undefined;
  return () => {
    table ??= load(url).catch((e) => {
      table = undefined;
      throw e;
    });
    return table;
  };
}

async function load(url: string): Promise<PublishedVowel[]> {
  // The built app has addresses relative to this script; Bun's development server gives paths on the site.
  const onSite = url.startsWith("/") && "document" in globalThis;
  const response = await fetch(new URL(url, onSite ? document.baseURI : import.meta.url));
  if (!response.ok) throw new Error("The table of published vowels could not be loaded.");
  return parseTable(await response.text());
}

export const PUBLISHED: PublishedTable[] = [
  {
    id: "peterson-barney-1952",
    name: "Peterson & Barney 1952",
    language: "American English",
    groups: ["men", "women", "children"],
    description: "10 vowels in h_d, twice each, by 33 men, 28 women and 15 children",
    source:
      "G.E. Peterson & H.L. Barney (1952). Control methods used in a study of the vowels. Journal of the Acoustical Society of America 24, 175–184.",
    load: loader(petersonBarney),
  },
  {
    id: "hillenbrand-1995",
    name: "Hillenbrand et al. 1995",
    language: "American English",
    groups: ["men", "women", "children"],
    description: "12 vowels in h_d by 45 men, 48 women and 46 children; where each vowel is steadiest",
    source:
      "J. Hillenbrand, L.A. Getty, M.J. Clark & K. Wheeler (1995). Acoustic characteristics of American English vowels. Journal of the Acoustical Society of America 97, 3099–3111.",
    load: loader(hillenbrand),
  },
  {
    id: "pols-van-nierop-1973",
    name: "Pols & Van Nierop 1973",
    language: "Dutch",
    groups: ["men", "women"],
    description: "12 vowels in h_t by 50 men and 25 women",
    source:
      "L.C.W. Pols, H.R.C. Tromp & R. Plomp (1973). Frequency analysis of Dutch vowels from 50 male speakers. Journal of the Acoustical Society of America 53, 1093–1101. D.J.P.J. van Nierop, L.C.W. Pols & R. Plomp (1973). Frequency analysis of Dutch vowels from 25 female speakers. Acustica 29, 110–118.",
    load: loader(polsVanNierop),
  },
  {
    id: "weenink-1985",
    name: "Weenink 1985",
    language: "Dutch",
    groups: ["men", "women", "children"],
    description: "12 vowels in isolation by 10 men, 10 women and 10 children",
    source:
      "D.J.M. Weenink (1985). Formant analysis of Dutch vowels from 10 children. Proceedings of the Institute of Phonetic Sciences of the University of Amsterdam 9, 45–52.",
    load: loader(weenink),
  },
];
