"""How well the probability of a word tells the words that were heard wrong.   usage: certainty.py WORKDIR
Reads WORKDIR/results/native.jsonl, from crates/parla-transcribe/examples/transcribe.rs."""
import json, sys
from difflib import SequenceMatcher
from pathlib import Path

from score_words import words

work = Path(sys.argv[1])
sets = json.loads((work / "data/sets/sets.json").read_text())
truth = {i["file"]: words(i["text"]) for s in sets.values() for i in s}
found = {}
for line in (work / "results/native.jsonl").read_text().splitlines():
    r = json.loads(line)
    file = r["file"].split("data/sets/")[1]
    parts = [(p, w["probability"]) for w in r["words"] for p in words(w["text"])]
    right = {j for m in SequenceMatcher(None, truth[file], [p for p, _ in parts], autojunk=False).get_matching_blocks() for j in range(m.b, m.b + m.size)}
    found.setdefault(file.split("/")[0], []).extend((p, k in right) for k, (_, p) in enumerate(parts))

for name, got in found.items():
    wrong, right = sorted(p for p, ok in got if not ok), [p for p, ok in got if ok]
    auc = sum((p > w) + 0.5 * (p == w) for w in wrong for p in right[:4000]) / len(wrong) / len(right[:4000])
    print(f"{name}: {len(got)} words, {len(wrong)} wrong; a wrong word is less probable than a right one in {auc:.0%} of pairs")
    for limit in (0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9):
        caught, false = sum(p < limit for p in wrong), sum(p < limit for p in right)
        print(f"  below {limit}: {caught / len(wrong):.0%} of the wrong, {false / len(right):.0%} of the right; {caught / max(1, caught + false):.0%} of those marked are wrong")
