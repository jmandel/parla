"""Folders for `mfa align` from the test recordings of parity/speech/get_testsets.py.   usage: make_corpora.py SETS OUT
OUT/SET/speakers/SPEAKER/FILE.wav + .txt: all files of a person together; OUT/SET/files/FILE/FILE.wav: each file is its own speaker.
OUT/items.json lists what was taken: all of timit, babble and hvd, 100 sentences of ked at random."""
import json, random, sys
from pathlib import Path

sets, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
all_ = json.loads((sets / "sets.json").read_text())
items = {k: all_[k] for k in ("timit", "babble", "hvd")}
items["ked"] = sorted(random.Random(20261227).sample(all_["ked"], 100), key=lambda i: i["file"])
for name, its in items.items():
    for i in its:
        i["key"] = Path(i["file"]).stem
        for folder in (out / name / "speakers" / i["speaker"], out / name / "files" / i["key"]):
            folder.mkdir(parents=True, exist_ok=True)
            link = folder / f"{i['key']}.wav"
            if not link.exists():
                link.symlink_to(sets / i["file"])
            link.with_suffix(".txt").write_text(i["text"])
(out / "items.json").write_text(json.dumps(items))
print({k: len(v) for k, v in items.items()})
