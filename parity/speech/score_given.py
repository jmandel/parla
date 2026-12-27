"""Which word of a short list was said, by the probability of each.   usage: score_given.py WORKDIR
Reads WORKDIR/results/given-hvd.jsonl and given-commands.jsonl, from crates/parla-transcribe/examples/score_words.rs.
"Centred" takes from each score what its word gets on average over all recordings of the set, as a whole session would allow: it needs no answers,
but every word has to occur about as often as the others. Ranges: 95%, resampling speakers."""
import json, random, sys
from pathlib import Path

import numpy as np

from score_words import words

work = Path(sys.argv[1])
sets = json.loads((work / "data/sets/sets.json").read_text())
LISTS = dict(hvd="had,hod,hawed,head,heard,hayed,hid,heed,hoed,hood,hud,who'd", commands="backward,bed,bird,cat,dog,down,eight,five,follow,forward,four,go,happy,house,learn,left,marvin,nine,no,off,on,one,right,seven,sheila,six,stop,three,tree,two,up,visual,wow,yes,zero")


def ranged(values, speakers):
    by = {}
    for v, s in zip(values, speakers):
        by.setdefault(s, []).append(v)
    g, r = list(by.values()), random.Random(1)
    means = sorted(np.mean(np.concatenate(r.choices(g, k=len(g)))) for _ in range(1000))
    return f"{np.mean(values):.1%} ({means[25]:.1%} to {means[974]:.1%})"


for name, words_ in LISTS.items():
    words_, items = words_.split(","), {i["file"]: i for i in sets[name]}
    rows = [json.loads(l) for l in (work / f"results/given-{name}.jsonl").read_text().splitlines()]
    files = [r["file"].split("data/sets/")[1] for r in rows]
    speakers = [items[f]["speaker"] for f in files]
    truth = np.array([words_.index(items[f]["text"]) for f in files])
    raw = np.array([[-99 if s is None else s for s in r["scores"]] for r in rows])
    print(f"\n{name}: {len(rows)} recordings of {len(words_)} words, {len(set(speakers))} speakers")
    print("  free writing, one piece, exactly the word:", ranged([words(r["readings"][0][0]) == words(words_[t]) for r, t in zip(rows, truth)], speakers))
    print("  the same, if it may not write nothing:    ", ranged([next((words(t) for t, _ in r["readings"] if words(t)), []) == words(words_[t]) for r, t in zip(rows, truth)], speakers))
    for kind, s in (("as it is", raw), ("centred", raw - raw.mean(axis=0))):
        right = s.argmax(axis=1) == truth
        print(f"  best of the list, {kind}: {ranged(right, speakers)}")
        if len(words_) > 12:
            r, nine = np.random.default_rng(0), []
            for _ in range(200):
                pick = r.choice(len(words_), 9, replace=False)
                rowsin = np.isin(truth, pick)
                nine.append(np.mean(pick[s[np.ix_(rowsin, pick)].argmax(axis=1)] == truth[rowsin]))
            print(f"    of nine words taken from it at random: {np.mean(nine):.1%} on average of 200 lists; the middle 95% of lists {np.percentile(nine, 2.5):.1%} to {np.percentile(nine, 97.5):.1%}")
        # A trial whose expected word is another: the expected word against the best of the others.
        n = len(rows)
        margin = lambda e: s[np.arange(n), e] - np.where(np.arange(len(words_)) == e[:, None], -np.inf, s).max(axis=1)
        same = margin(truth)
        other = np.concatenate([margin((truth + k) % len(words_)) for k in range(1, len(words_))])
        print("    said wrong when another word was expected: " + "; ".join(f"pointing out {np.mean(same < c):.0%} of right trials finds {np.mean(other < c):.1%} of the wrong ones" for c in np.quantile(same, [0.02, 0.05, 0.1])))
        for i, w in enumerate(words_):
            if name == "hvd":
                m = truth == i
                guesses = np.bincount(s[m].argmax(axis=1), minlength=len(words_))
                top = np.argsort(-guesses)[:3]
                print(f"      {w}: {right[m].mean():.0%}  " + ", ".join(f"{words_[k]} {guesses[k]}" for k in top if guesses[k]))
