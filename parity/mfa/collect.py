"""One CSV per set and aligner (file, speaker, tier, label, start, end) from the folders of `mfa align --output_format csv` and from align.praat's lists.
usage: collect.py ITEMS.json ALIGNDIR OUT"""
import csv, json, shutil, sys
from pathlib import Path

items, src, out = json.loads(Path(sys.argv[1]).read_text()), Path(sys.argv[2]), Path(sys.argv[3])
out.mkdir(exist_ok=True)


def write(name, rows):
    with open(out / f"{name}.csv", "w", newline="", encoding="utf8") as f:
        w = csv.writer(f)
        w.writerow(["file", "speaker", "tier", "label", "start", "end"])
        w.writerows(rows)
    print(name, len({r[0] for r in rows}), "files", len(rows), "intervals")


for d in sorted(src.iterdir()):
    set_ = d.name.split(".")[0]
    if set_ not in items:
        continue
    speaker = {i["key"]: i["speaker"] for i in items[set_]}
    if d.suffix == ".csv":  # align_alone.py writes this form already
        shutil.copy(d, out / d.name)
    elif d.is_dir():
        rows = []
        for f in sorted(d.rglob("*.csv")):
            if f.stem in speaker:
                rows += [[f.stem, speaker[f.stem], r["Type"], r["Label"], f"{float(r['Begin']):.4f}", f"{float(r['End']):.4f}"] for r in csv.DictReader(open(f, encoding="utf8"))]
        write(d.name, rows)
for f in sorted(src.glob("praat-*.tsv")):
    set_ = f.stem.split("-")[1]
    speaker = {i["key"]: i["speaker"] for i in items[set_]}
    rows = []
    for l in f.read_text(encoding="utf8").splitlines():
        p, tier, label, a, b = l.split("\t")
        rows.append([Path(p).stem, speaker[Path(p).stem], "words" if tier.endswith("word") else "phones", label, a, b])
    write(f"{set_}.praat", rows)
