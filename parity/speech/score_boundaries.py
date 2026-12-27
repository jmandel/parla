"""Distance of an aligner's boundaries from people's.   usage: score_boundaries.py WORKDIR NAME
Reads WORKDIR/results/NAME-timit.tsv and NAME-hvd.tsv (file, tier, label, start, end) and data/sets/sets.json.
Ranges are 95% intervals from resampling: speakers with replacement, 2000 times."""
import json, re, sys
from collections import defaultdict
from pathlib import Path

import numpy as np

work, name = Path(sys.argv[1]), sys.argv[2]
sets = json.loads((work / "data/sets/sets.json").read_text())
norm = lambda w: re.sub(r"[^a-z']", "", w.lower())


def read(set_):
    got = defaultdict(lambda: defaultdict(list))
    for l in (work / f"results/{name}-{set_}.tsv").read_text().splitlines():
        f, tier, label, a, b = l.split("\t")
        got[f]["words" if tier.endswith("word") else "phones"].append((label, float(a), float(b)))
    return got


def report(what, errors):
    """errors: speaker -> list of differences in s"""
    keys, rng = list(errors), np.random.default_rng(0)
    stats = lambda e: np.array([np.median(np.abs(e)) * 1000, np.mean(np.abs(e) <= 0.02) * 100, np.mean(np.abs(e) <= 0.05) * 100, np.median(e) * 1000])
    e = np.concatenate([errors[k] for k in keys])
    boot = np.array([stats(np.concatenate([errors[k] for k in rng.choice(keys, len(keys))])) for _ in range(2000)])
    lo, hi = np.percentile(boot, [2.5, 97.5], axis=0)
    s = stats(e)
    print(f"{what}: n={len(e)}, speakers={len(keys)}; median error {s[0]:.1f} ms ({lo[0]:.1f} to {hi[0]:.1f}); within 20 ms {s[1]:.1f}% ({lo[1]:.1f} to {hi[1]:.1f}); within 50 ms {s[2]:.1f}% ({lo[2]:.1f} to {hi[2]:.1f}); median signed {s[3]:+.1f} ms")


got = read("timit")
inner, first, last, skipped = defaultdict(list), defaultdict(list), defaultdict(list), []
for i in sets["timit"]:
    ours, ref = got[i["file"]]["words"], i["words"]
    if [norm(w[0]) for w in ours] != [norm(w[0]) for w in ref]:
        skipped.append(i["file"])
        continue
    s = i["speaker"]
    first[s].append(ours[0][1] - ref[0][1])
    last[s].append(ours[-1][2] - ref[-1][2])
    for k in range(1, len(ref)):
        inner[s].append(ours[k][1] - ref[k][1])
print(f"{name}: words of TIMIT; {len(skipped)} of {len(sets['timit'])} sentences left out because the words are divided differently: {skipped[:8]}")
report("start of a word inside a sentence", inner)
report("start of the first word", first)
report("end of the last word", last)

got = read("hvd")
on, off, missing = defaultdict(list), defaultdict(list), 0
for i in sets["hvd"]:
    if i["file"] not in got or not i["vowel"]:
        continue
    vowel = [p for p in got[i["file"]]["phones"] if p[0] not in ("h", "d")]
    if not vowel:
        missing += 1
        continue
    on[i["speaker"]].append(vowel[0][1] - i["vowel"][0])
    off[i["speaker"]].append(vowel[-1][2] - i["vowel"][1])
print(f"vowels of h_d words; {missing} without a vowel interval")
report("start of the vowel", on)
report("end of the vowel", off)
