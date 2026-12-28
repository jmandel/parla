"""`parla align --separate-silence` on a set, as CSV like collect.py's.   usage: parla_align.py PARLA ITEMS.json SETS SET OUT.csv"""
import csv, json, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

parla, items, sets, set_, out = sys.argv[1:]
with tempfile.TemporaryDirectory() as tmp:
    def one(i):
        t = Path(tmp) / f"{i['key']}.TextGrid"
        subprocess.run([parla, "align", f"{sets}/{i['file']}", "--text", i["text"], "--separate-silence", "-o", t], check=True, capture_output=True, timeout=60)
        rows = []
        for part in re.split(r"item \[\d+\]:", t.read_text(encoding="utf8"))[1:]:
            name = re.search(r'name = "(.*?)"', part)[1]
            if "/" not in name:
                continue
            tier = "words" if name.endswith("/word") else "phones"
            rows += [[i["key"], i["speaker"], tier, l, a, b] for a, b, l in re.findall(r'xmin = (\S+)\s+xmax = (\S+)\s+text = "(.*?)"', part) if l]
        return rows
    with ThreadPoolExecutor(4) as pool:
        rows = [r for x in pool.map(one, json.loads(Path(items).read_text())[set_]) for r in x]
with open(out, "w", newline="", encoding="utf8") as f:
    w = csv.writer(f)
    w.writerow(["file", "speaker", "tier", "label", "start", "end"])
    w.writerows(rows)
print(set_, len({r[0] for r in rows}), "files")
