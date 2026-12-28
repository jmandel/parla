"""Do the dumps of dump_reference.py agree with the program `mfa align_one` itself?   usage: check_cli.py DUMPS (with folders default and align_one_cli)"""
import json, re, sys
from pathlib import Path

d = Path(sys.argv[1])
bad = 0
for f in sorted((d / "align_one_cli").glob("*.TextGrid")):
    t = f.read_text(encoding="utf8")
    tiers = {}
    for part in re.split(r"item \[\d+\]:", t)[1:]:
        name = re.search(r'name = "(.*?)"', part)[1]
        tiers[name] = [(l, float(a), float(b)) for a, b, l in re.findall(r'xmin = (\S+)\s+xmax = (\S+)\s+text = "(.*?)"', part) if l]
    p = json.loads((d / "default" / f.stem / "alignment.json").read_text())["pass_1"]["words"]
    ours = {"words": [(w["label"], w["begin"], w["end"]) for w in p], "phones": [tuple(q) for w in p for q in w["phones"]]}
    for n in ("words", "phones"):
        a, b = tiers[n], [x for x in ours[n] if x[0] not in ("<eps>",)]
        a = [x for x in a if x[0] not in ("<eps>",)]
        same = [x[0] for x in a] == [x[0] for x in b] and all(abs(x[1] - y[1]) < 2e-6 and abs(x[2] - y[2]) < 2e-6 for x, y in zip(a, b))
        bad += not same
        print(f.stem, n, len(a), "same" if same else f"DIFFERENT {a[:3]} {b[:3]} {a[-1]} {b[-1]}")
print("all the same" if not bad else f"{bad} differ")
