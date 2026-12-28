"""Distance of several aligners' boundaries from people's, on the same boundaries for all of them.
usage: score.py ITEMS.json BOUNDARIES SET ALIGNER... [--json OUT] [--detail OUT.csv] [--baseline ALIGNER]      BOUNDARIES/SET.ALIGNER.csv from collect.py
Statistics as in parity/speech/score_boundaries.py: ranges are 95%, speakers drawn again 2000 times (ked has one speaker: its sentences are drawn); also gross errors (over 100 ms), signed median, and the paired difference
to the baseline (default: the first aligner), from the same draws.

Words: the letters of the sentence are counted; a boundary is the start of a word of the corpus at letter n. An aligner has it if one of its words starts at letter n: "of a" as one
word lacks the start of "a". Only boundaries that every aligner has are scored.
Phones: the corpus' phones (closure and release joined) and each aligner's phones are matched within the sentence by the cheapest edit path over classes of sounds (CLASSES). A
boundary is scored if the two phones on its sides follow each other directly in the corpus and both are matched to two phones that follow each other directly in every aligner. So
boundaries at pauses, at a glottal stop [q], inside a sound that one side divides (AH0 N for [en]) and where another pronunciation was chosen are left out, for all aligners."""
import argparse, csv, json, re, unicodedata
from collections import defaultdict
from pathlib import Path

import numpy as np

a = argparse.ArgumentParser()
a.add_argument("items"), a.add_argument("boundaries"), a.add_argument("set"), a.add_argument("aligners", nargs="+")
a.add_argument("--json"), a.add_argument("--detail"), a.add_argument("--baseline"), a.add_argument("--without-word", help="hvd: leave this word out")
a = a.parse_args()
items = json.loads(Path(a.items).read_text())[a.set]
skipped = [i["key"] for i in items if "INTRUSIVE" in i["text"]]  # ked: the "text" has a remark in it that nobody said
items = [i for i in items if i["key"] not in skipped and i["text"] != a.without_word]
one_speaker = len({i["speaker"] for i in items}) == 1
base = a.baseline or a.aligners[0]

# A sound: (group, name). Same name costs nothing, same group a little, another group nearly as much as leaving both out.
V, S, F, N, L, G = "vowel", "stop", "fricative", "nasal", "liquid", "glide"
CLASSES = {}
for group, text in {
    V: "aa=aa ɑ ɑː ɑːɹ ɒ ɒː a aː ɐː|ae=ae æ a|ah=ah ʌ ɐ ɜ|ax=ax ax-h ə|ao=ao ɔ ɔː oː oːɹ ɔːɹ ɔɹ|aw=aw aʊ æw|ay=ay ai aɪ aj aɪə aɪɚ|eh=eh ɛ e ɛː ɛɹ|er=er axr ɜː ɝ ɚ ɜːː|ey=ey eɪ ej|ih=ih ix ɪ ᵻ ɪɹ|"
       "iy=iy iː i iə|ow=ow oʊ əw əʊ|oy=oy ɔɪ ɔj|uh=uh ʊ ʊɹ|uw=uw ux uː u ʉː ʉ",
    S: "p=p pʰ pʲ pʷ pcl|b=b bʲ bcl|t=t tʰ tʲ tʷ t̪ ʈ ʈʲ ʈʷ tcl ʔ|d=d dʲ d̪ ɖ dcl|dx=dx ɾ ɾʲ|k=k kʰ kʷ c cʰ cʷ kcl|g=g ɡ ɡʷ ɟ ɟʷ gcl|ch=ch tʃ|jh=jh dʒ",
    F: "f=f fʲ fʷ|v=v vʲ vʷ ʋ|th=th θ|dh=dh ð|s=s|z=z|sh=sh ʃ|zh=zh ʒ|hh=hh hv h ç ɦ",
    N: "m=m em mʲ ɱ m̩ m=|n=n en nx n̩ ɲ ɾ̃ n= n̩ː|ng=ng eng ŋ ŋ̍",
    L: "l=l el ll ɫ ɫ̩ ʎ əl l=|r=r ɹ ɻ",
    G: "w=w ʍ|y=y j",
}.items():
    for entry in text.split("|"):
        name, _, labels = entry.partition("=")
        for x in labels.split():
            CLASSES.setdefault(unicodedata.normalize("NFD", x), (group, name))
# Pairs that are the same sound in fast speech or in another notation.
NEAR = {frozenset(p) for p in [("ah", "ax"), ("ih", "ax"), ("ih", "iy"), ("aa", "ao"), ("t", "dx"), ("d", "dx"), ("eh", "ae"), ("uh", "uw"), ("uh", "ax"), ("er", "r"), ("er", "ax"),
                               ("ah", "aa"), ("z", "s"), ("eh", "ih"), ("ow", "ao"), ("l", "ow"), ("n", "dx"), ("t", "d"), ("th", "dh"), ("v", "f"), ("jh", "zh"), ("ch", "sh")]}
unknown = defaultdict(int)


def sound(label):
    x = unicodedata.normalize("NFD", re.sub(r"[ˈˌ0-9]", "", label).lower())
    if x in CLASSES:
        return CLASSES[x]
    unknown[label] += 1
    return ("?", label)


def cost(p, q):
    if p == q:
        return 0
    if frozenset((p[1], q[1])) in NEAR:
        return 0.4
    return 0.9 if p[0] == q[0] else 1.9


def match(ref, hyp):
    """Index in hyp for each phone of ref, or None."""
    m, n = len(ref), len(hyp)
    d = np.zeros((m + 1, n + 1))
    d[:, 0], d[0, :] = np.arange(m + 1), np.arange(n + 1)
    for i in range(m):
        for j in range(n):
            d[i + 1, j + 1] = min(d[i, j] + cost(ref[i], hyp[j]), d[i, j + 1] + 1, d[i + 1, j] + 1)
    out, i, j = [None] * m, m, n
    while i and j:
        if d[i, j] == d[i - 1, j - 1] + cost(ref[i - 1], hyp[j - 1]):
            i, j = i - 1, j - 1
            out[i] = j
        elif d[i, j] == d[i - 1, j] + 1:
            i -= 1
        else:
            j -= 1
    return out


PAUSE = {"h#", "pau", "epi", "sil", "q", "<eps>", "", "spn", "<unk>"}


def ref_phones(rows):
    """[(sound, start, end)]; a closure joins its release; pauses and [q] are gone, so their neighbours do not touch."""
    out = []
    for l, s, e in rows:
        if l in PAUSE:
            continue
        x = sound(l)
        # [dcl jh], [tcl ch] and [dcl d] are one sound.
        if out and out[-1][3].endswith("cl") and abs(out[-1][2] - s) < 1e-4 and not l.endswith("cl") and (x[1] == out[-1][0][1] or x[1] in ("jh", "ch", "dx") and out[-1][0][1] in "td"):
            out[-1] = (x, out[-1][1], e, l)
        else:
            out.append((x, s, e, l))
    return out


letters = lambda w: re.sub(r"[^a-z]", "", w.lower())


def starts(words):
    """letter number -> start in s"""
    out, n = {}, 0
    for l, s, e in words:
        t = letters(l)
        if t:
            out.setdefault(n, (s, t))
            n += len(t)
    return out, n


hyp = {}
for h in a.aligners:
    t = defaultdict(lambda: defaultdict(list))
    for r in csv.DictReader(open(Path(a.boundaries) / f"{a.set}.{h}.csv", encoding="utf8")):
        if r["label"] not in ("<eps>", "sil", ""):
            t[r["file"]][r["tier"]].append((r["label"], float(r["start"]), float(r["end"])))
    hyp[h] = t

err = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))  # what -> aligner -> speaker -> errors
detail, missing, count = [], {h: [i["key"] for i in items if i["key"] not in hyp[h]] for h in a.aligners}, defaultdict(int)


def add(what, i, where, ref, got):
    """got: aligner -> time or None"""
    count[what, "all"] += 1
    for h, t in got.items():
        if t is None:
            count[what, h] += 1
    if any(t is None for t in got.values()):
        return
    count[what, "scored"] += 1
    for h, t in got.items():
        err[what][h][i["key"] if one_speaker else i["speaker"]].append(t - ref)
        detail.append([a.set, what, h, i["key"], i["speaker"], where, f"{ref:.4f}", f"{t:.4f}"])


for i in items:
    k = i["key"]
    if a.set == "hvd":
        if not i["vowel"]:
            count["vowel start", "no reference"] += 1
            continue
        v = {h: [p for p in hyp[h][k]["phones"] if sound(p[0])[1] not in ("hh", "d", "dx", "t")] if k in hyp[h] else [] for h in a.aligners}
        add("vowel start", i, i["text"], i["vowel"][0], {h: x[0][1] if x else None for h, x in v.items()})
        add("vowel end", i, i["text"], i["vowel"][1], {h: x[-1][2] if x else None for h, x in v.items()})
        continue
    if "words" in i:
        ref, n = starts([tuple(w) for w in i["words"]])
        got = {}
        for h in a.aligners:
            s, m = starts(hyp[h][k]["words"]) if k in hyp[h] else ({}, 0)
            got[h] = s if m == n else {}
        rows = [tuple(w) for w in i["words"] if letters(w[0])]
        pause_before = {}
        for (p, q), pos in zip(zip(rows, rows[1:]), sorted(ref)[1:]):
            pause_before[pos] = q[1] - p[2] > 0.03
        for pos, (t, w) in sorted(ref.items()):
            what = "first word start" if pos == 0 else "word start"
            g = {h: got[h].get(pos, (None,))[0] for h in a.aligners}
            add(what, i, w, t, g)
            if pos:
                add("word start after a pause" if pause_before[pos] else "word start, no pause before", i, w, t, g)
        add("last word end", i, rows[-1][0], rows[-1][2], {h: hyp[h][k]["words"][-1][2] if got[h] else None for h in a.aligners})
    ref = ref_phones(i["phones"])
    ours = {}
    for h in a.aligners:
        p = [(sound(l), s, e) for l, s, e in hyp[h][k]["phones"] if l not in PAUSE] if k in hyp[h] else []
        ours[h] = (p, match([r[0] for r in ref], [x[0] for x in p]))
    for x in range(1, len(ref)):
        if abs(ref[x - 1][2] - ref[x][1]) > 1e-4:
            count["phone boundary", "at a pause or [q]"] += 1
            continue
        g = {}
        for h, (p, m) in ours.items():
            u, v = m[x - 1], m[x]
            g[h] = p[v][1] if u is not None and v == u + 1 and abs(p[u][2] - p[v][1]) < 1e-3 else None
        add("phone boundary", i, f"{ref[x - 1][3]}|{ref[x][3]}", ref[x][1], g)
        kind = {(True, False): "vowel to consonant", (False, True): "consonant to vowel", (True, True): "two vowels", (False, False): "two consonants"}
        add("phones " + kind[ref[x - 1][0][0] == V, ref[x][0][0] == V], i, "", ref[x][1], g)

names = ["median_ms", "within_20", "within_50", "over_100", "signed_ms", "mean_ms"]
stat = lambda e: np.array([np.median(np.abs(e)) * 1000, np.mean(np.abs(e) <= 0.02 + 1e-9) * 100, np.mean(np.abs(e) <= 0.05 + 1e-9) * 100, np.mean(np.abs(e) > 0.1) * 100, np.median(e) * 1000,
                           np.mean(np.abs(e)) * 1000])
result = {}
for what, by in err.items():
    speakers = sorted(next(iter(by.values())))
    draws = np.random.default_rng(0).choice(len(speakers), (2000, len(speakers)))
    val, boot = {}, {}
    for h in a.aligners:
        val[h] = stat(np.concatenate([by[h][s] for s in speakers]))
        arr = [np.array(by[h][s]) for s in speakers]
        boot[h] = np.array([stat(np.concatenate([arr[x] for x in d])) for d in draws])
    print(f"\n{a.set}, {what}: {count[what, 'scored']} of {count[what, 'all']} scored, {len(speakers)} {"sentences of one speaker" if one_speaker else "speakers"}; lacking: " + ", ".join(f"{h} {count[what, h]}" for h in a.aligners))
    print(f"{'':24s} median ms          within 20 ms      within 50 ms      over 100 ms       signed  mean | minus {base}: median, within 20, within 50, over 100")
    for h in a.aligners:
        r = result.setdefault(what, {"n": count[what, "scored"], "of": count[what, "all"], "speakers": len(speakers)}).setdefault(h, {})
        text = f"{h:24s}"
        for j, nm in enumerate(names):
            lo, hi = np.percentile(boot[h][:, j], [2.5, 97.5])
            r[nm] = [round(float(x), 2) for x in (val[h][j], lo, hi)]
            text += f" {val[h][j]:5.1f} ({lo:.1f}-{hi:.1f})" .ljust(19) if j < 4 else f" {val[h][j]:+.1f}" if j == 4 else f" {val[h][j]:.1f}"
        if h != base:
            text += " |"
            for j in range(4):
                lo, hi = np.percentile(boot[h][:, j] - boot[base][:, j], [2.5, 97.5])
                r["diff_" + names[j]] = [round(float(x), 2) for x in (val[h][j] - val[base][j], lo, hi)]
                text += f" {val[h][j] - val[base][j]:+.1f} ({lo:+.1f} {hi:+.1f})"
        print(text)
print("\nleft out, the text is damaged:", skipped or "none")
print("files without a result:", {h: m for h, m in missing.items() if m} or "none")
print("phone boundaries of the corpus at a pause or [q], never scored:", count["phone boundary", "at a pause or [q]"], "; labels without a class:", dict(unknown))
if a.json:
    Path(a.json).write_text(json.dumps(result, indent=1))
if a.detail:
    with open(a.detail, "w", newline="", encoding="utf8") as f:
        w = csv.writer(f)
        w.writerow(["set", "boundary", "aligner", "file", "speaker", "where", "human", "aligner_time"])
        w.writerows(detail)
