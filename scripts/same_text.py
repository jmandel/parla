#!/usr/bin/env python3
"""Lists files and long lines that this repository's history shares with another folder. Used by check-publish.sh:

    same_text.py <folder with blobs> <list of blobs> <other folder> [folder in it that must not be opened ...]
"""
import hashlib
import os
import re
import sys
from collections import defaultdict
from pathlib import Path

LONG = 50  # characters, without spaces at the ends
TEXT = {".c", ".cpp", ".csv", ".h", ".hpp", ".html", ".jl", ".js", ".json", ".m", ".md", ".mjs", ".praat", ".py", ".r", ".rs", ".rst", ".sh", ".tex", ".toml", ".ts", ".tsx", ".txt", ".yaml", ".yml", ""}
LICENCES = {"LICENSE", "web/public/licences.txt"}
SKIPPED = {".git", "node_modules", "target", "__pycache__", ".venv", "venv", "site-packages"}

blobs, listing, other = Path(sys.argv[1]), Path(sys.argv[2]), os.path.realpath(sys.argv[3])
closed = {os.path.join(other, p.strip("/")) for p in sys.argv[4:]}


def lines_of(data):
    if b"\0" in data[:4096]:
        return
    for line in data.decode("utf-8", "replace").splitlines():
        line = re.sub(r"\s+", " ", line.strip().lstrip("#/*%!> ")).strip()
        if len(line) >= LONG and re.search(r"[A-Za-z]{3}.*[A-Za-z]{3}", line):
            yield line


names, ours, lines = {}, defaultdict(dict), defaultdict(set)
for entry in listing.read_text().splitlines():
    _, blob, size, name = entry.split(" ", 3)
    names[blob] = name
    path = blobs / blob
    if path.exists():
        data = path.read_bytes()
        if len(data) > 40:
            ours[len(data)][hashlib.sha1(data).digest()] = name
        if not name.startswith("parity/expected/") and name not in LICENCES:
            for line in lines_of(data):
                lines[line].add(name)

files, shared, read = 0, defaultdict(set), 0
for folder, inner, found in os.walk(other):
    inner[:] = [d for d in inner if d not in SKIPPED and os.path.join(folder, d) not in closed and not os.path.islink(os.path.join(folder, d))]
    for file in found:
        path = os.path.join(folder, file)
        if os.path.islink(path) or not os.path.isfile(path):
            continue
        size = os.path.getsize(path)
        text = size < 2_000_000 and os.path.splitext(file)[1].lower() in TEXT
        if size not in ours and not text:
            continue
        with open(path, "rb") as f:
            data = f.read()
        read += 1
        if (same := ours.get(size, {}).get(hashlib.sha1(data).digest())) is not None:
            print(f"same file    {same} = {os.path.relpath(path, other)}")
        if text:
            for line in lines_of(data):
                if line in lines:
                    shared[line].add(os.path.relpath(path, other))

for line, where in sorted(shared.items(), key=lambda x: sorted(lines[x[0]])):
    print(f"same line    {', '.join(sorted(lines[line])[:3])} = {sorted(where)[0]}{f' and {len(where) - 1} more' if len(where) > 1 else ''}: {line[:120]}")
print(f"{read} files read in {other}", file=sys.stderr)
