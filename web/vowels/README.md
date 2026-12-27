# Published vowels

The tables that Praat 7.0.04 makes with "Create formant table", unchanged. `parity/scripts/make_vowel_tables.praat` writes these
files; running it again must give the same bytes. They are licensed as Praat is (GPL); see `../samples/LICENSES.md`.

| File | Vowels | Publication |
|---|---|---|
| `peterson-barney-1952.csv` | 10 American English vowels in h_d, twice each, by 33 men, 28 women and 15 children: 1520 | G.E. Peterson & H.L. Barney (1952). Control methods used in a study of the vowels. *Journal of the Acoustical Society of America* 24, 175–184 |
| `pols-van-nierop-1973.csv` | 12 Dutch vowels in h_t by 50 men and 25 women: 900 | L.C.W. Pols, H.R.C. Tromp & R. Plomp (1973). Frequency analysis of Dutch vowels from 50 male speakers. *Journal of the Acoustical Society of America* 53, 1093–1101. D.J.P.J. van Nierop, L.C.W. Pols & R. Plomp (1973). Frequency analysis of Dutch vowels from 25 female speakers. *Acustica* 29, 110–118 |
| `weenink-1985.csv` | 12 Dutch vowels in isolation by 10 men, 10 women and 10 children: 360 | D.J.M. Weenink (1985). Formant analysis of Dutch vowels from 10 children. *Proceedings of the Institute of Phonetic Sciences of the University of Amsterdam* 9, 45–52 |
| `hillenbrand-1995.csv` | 12 American English vowels in h_d by 45 men, 48 women and 46 children: 1668 | J. Hillenbrand, L.A. Getty, M.J. Clark & K. Wheeler (1995). Acoustic characteristics of American English vowels. *Journal of the Acoustical Society of America* 97, 3099–3111 |

## Columns

- `Type`: m, w, c = man, woman, child. `Sex`: m, f. `Speaker`: number; in Hillenbrand and others it starts again for each combination of the two.
- `Vowel`: the authors' name for the vowel. `IPA`: the symbol, in Praat's spelling (`\ic` = ɪ), but in Unicode in Hillenbrand and others.
- `F0`, `F1`, `F2`, `F3`: Hz. `L1`, `L2`, `L3`: level of the formant, dB below the overall level.
- Hillenbrand and others: `F1` to `F3` where the vowel is steadiest; `F1_10` to `F3_80` at 10% to 80% of its duration; 0 = could not be measured.
  `perc` = percentage of 20 listeners who heard the intended vowel; `iy` to `er` = how many heard each vowel.
- **`f0` and `dur` of Hillenbrand and others are exchanged in Praat 7.0.04:** `f0` holds the duration in ms, and `dur` the
  fundamental frequency in Hz divided by 1000. (By their headings, men would have 238 Hz and women 297 Hz, with vowels of 131 and 220 ms.)
  `web/src/vowels/published.ts` puts this right for the app; the file is as Praat makes it.
