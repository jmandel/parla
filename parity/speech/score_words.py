"""Word error rate of what each recogniser heard, with 95% ranges from resampling utterances (speakers where there are several).
usage: score_words.py WORKDIR [SET...]"""
import json, random, re, sys
from pathlib import Path

CONTRACTIONS = {"n't": " not", "'re": " are", "'ll": " will", "'ve": " have", "'m": " am"}
SPELLINGS = {"okay": "ok", "mister": "mr", "missus": "mrs", "doctor": "dr", "colour": "color", "grey": "gray"}

def words(text):
    text = text.lower().replace("’", "'").replace("won't", "will not").replace("can't", "can not").replace("cannot", "can not")
    for a, b in CONTRACTIONS.items():
        text = text.replace(a, b)
    return [SPELLINGS.get(w, w) for w in re.sub(r"[^a-z0-9' ]", " ", text).replace("'", "").split()]

def errors(a, b):
    row = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        previous, row[0] = row[0], i
        for j, y in enumerate(b, 1):
            previous, row[j] = row[j], min(row[j] + 1, row[j - 1] + 1, previous + (x != y))
    return row[-1]

if __name__ == "__main__":
    work = Path(sys.argv[1])
    sets = json.loads((work / "data/sets/sets.json").read_text())
    for name in sys.argv[2:] or sets:
        items = [i for i in sets[name] if i.get("text")]
        print(f"\n{name}: {len(items)} recordings")
        for file in sorted((work / "results").glob("*.json")):
            heard = json.loads(file.read_text()).get(name)
            if not isinstance(heard, dict):
                continue
            groups = {}
            exact = 0
            for i in items:
                truth, got = words(i["text"]), words(heard.get(i["file"], {}).get("text") or "")
                e = errors(truth, got)
                exact += e == 0
                groups.setdefault(i.get("speaker", i["file"]) if len({k.get("speaker") for k in items}) > 5 else i["file"], []).append((e, len(truth)))
            rate = lambda gs: sum(e for g in gs for e, _ in g) / sum(n for g in gs for _, n in g)
            g, r = list(groups.values()), random.Random(1)
            samples = sorted(rate(r.choices(g, k=len(g))) for _ in range(1000))
            print(f"  {file.stem:22} {rate(g):6.1%} ({samples[25]:.1%} to {samples[974]:.1%}), without an error {exact / len(items):.0%}")
