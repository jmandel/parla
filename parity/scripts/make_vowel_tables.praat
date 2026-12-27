# Creates web/vowels/*.csv: the tables of published vowels that Praat 7.0.04 contains, unchanged.
# Run: praat --FULL-TRUST --run make_vowel_tables.praat <output folder>
form: "Make vowel tables"
    sentence: "Folder", "../../web/vowels"
endform
Text writing preferences: "UTF-8"
t = Create formant table (Peterson & Barney 1952)
Save as comma-separated file: folder$ + "/peterson-barney-1952.csv"
removeObject: t
t = Create formant table (Pols & Van Nierop 1973)
Save as comma-separated file: folder$ + "/pols-van-nierop-1973.csv"
removeObject: t
t = Create formant table (Weenink 1985)
Save as comma-separated file: folder$ + "/weenink-1985.csv"
removeObject: t
t = Create formant table (Hillenbrand et al. 1995)
Save as comma-separated file: folder$ + "/hillenbrand-1995.csv"
removeObject: t
