"""How far the phones of two alignments agree.   usage: same.py OURS.csv THEIRS.csv [-v]
Both as parity/mfa/align_alone.py writes them. Counts starts of phones in files where both have the same phones, and names the others."""
import csv, sys
from collections import Counter, defaultdict


def read(path):
    got = defaultdict(list)
    for r in csv.DictReader(open(path, encoding="utf8")):
        if r["tier"] == "phones":
            got[r["file"]].append((r["label"], round(float(r["start"]) * 1000)))
    return got


a, b = read(sys.argv[1]), read(sys.argv[2])
moved, other, files = Counter(), [], 0
for f in sorted(set(a) | set(b)):
    x, y = a.get(f, []), b.get(f, [])
    if [p[0] for p in x] != [p[0] for p in y]:
        other.append(f)
        continue
    d = [p[1] - q[1] for p, q in zip(x, y)]
    moved.update(abs(v) for v in d)
    files += any(d)
    if "-v" in sys.argv and any(d):
        print(f, [v for v in d if v])
n = sum(moved.values())
within = lambda ms: sum(c for v, c in moved.items() if v <= ms)
print(f"{len(a)} and {len(b)} files; {n} starts of phones: {moved[0]} equal ({100 * moved[0] / max(n, 1):.2f}%), within 10 ms {100 * within(10) / max(n, 1):.2f}%, "
      f"within 20 ms {100 * within(20) / max(n, 1):.2f}%, most {max(moved, default=0)} ms; {files} files with a moved start; {len(other)} files with other phones: {other[:12]}")
