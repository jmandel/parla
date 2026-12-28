"""The real MFA's answers for the sample recordings, small enough for git.   usage: expected.py DUMPS > parity/mfa/expected/mfa.txt
DUMPS is a folder of dump_reference.py's folders with the dither of the model. Of each: name, words as MFA has them, phones with starts in ms."""
import json, sys
from pathlib import Path

for f in sorted(Path(sys.argv[1]).glob("*/alignment.json")):
    if f.parent.name.startswith("timit"):  # not for git
        continue
    i = json.loads(f.read_text())
    print("recording", f.parent.name, i["text"], sep="\t")
    for w in i["pass_1"]["words"]:
        print("word", w["label"], round(w["begin"] * 1000) if "begin" in w else "", sep="\t")
        for p in w["phones"]:
            print("phone", p[0], round(p[1] * 1000), sep="\t")
