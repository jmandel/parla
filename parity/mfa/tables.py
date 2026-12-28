"""Markdown tables from score.py's JSON.   usage: tables.py SCORES"""
import json, sys
from pathlib import Path

d = Path(sys.argv[1])
NAMES = {"praat": "Praat", "parla-silence": "Praat's method, silence separate (Parla)", "arpa.alone": "MFA arpa, one pass, file alone", "arpa.files": "MFA arpa, two passes, file alone",
         "arpa.speakers": "MFA arpa, adapted to the speaker", "mfa.alone": "MFA mfa, one pass, file alone", "mfa.files": "MFA mfa, two passes, file alone", "mfa.speakers": "MFA mfa, adapted to the speaker"}
PICK = [("timit", "word start"), ("timit", "phone boundary"), ("babble", "word start"), ("babble", "phone boundary"), ("ked", "phone boundary"), ("hvd", "vowel start"), ("hvd", "vowel end"),
        ("timit", "word start after a pause"), ("timit", "first word start"), ("timit", "last word end")]
for s, w in PICK:
    v = json.loads((d / f"{s}.json").read_text())[w]
    print(f"\n**{s}, {w}**: {v['n']} of {v['of']} scored, " + ("99 sentences of one speaker" if s == "ked" else f"{v['speakers']} speakers"))
    print("\n| | Median error, ms | Within 20 ms | Within 50 ms | Over 100 ms | Signed median, ms |\n|---|---:|---:|---:|---:|---:|")
    for h in NAMES:
        x = v[h]
        if h == "parla-silence" and w not in ("first word start", "last word end"):
            continue
        r = lambda k, u, p: f"{x[k][0]:.{p}f}{u} ({x[k][1]:.{p}f} to {x[k][2]:.{p}f})"
        print(f"| {NAMES[h]} | {r('median_ms', '', 1)} | {r('within_20', '%', 1)} | {r('within_50', '%', 1)} | {r('over_100', '%', 1)} | {x['signed_ms'][0]:+.1f} |")
