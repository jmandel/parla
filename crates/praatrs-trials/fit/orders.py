#!/usr/bin/env python3
"""Fits the weights in src/order.rs: whether a value at an LPC order is within 10 % of the hand-measured one.

    hillenbrand orders FOLDER > orders.tsv        (examples/hillenbrand.rs)
    python3 fit/orders.py orders.tsv

A logistic model of the features in src/quality.rs and the distance from the order that is usual for the voice.
Everything reported is for talkers that were left out (5 parts, divided by talker); the last fit uses all.
"""
import sys
from collections import defaultdict
import numpy as np
from scipy.optimize import minimize

USUAL = {"Male": 12, "Female": 10, "Child": 9}
CONSIDERED = {"Male": range(9, 16), "Female": range(7, 14), "Child": range(7, 13)}
PENALTY = 1e-3


def fit(x, y):
    def loss(w):
        z = x @ w
        p = 1 / (1 + np.exp(-z))
        value = np.mean(np.logaddexp(0, z) - y * z) + PENALTY * w[1:] @ w[1:]
        gradient = x.T @ (p - y) / len(y)
        gradient[1:] += 2 * PENALTY * w[1:]
        return value, gradient

    return minimize(loss, np.zeros(x.shape[1]), jac=True, method="L-BFGS-B", options={"maxiter": 2000}).x


def main():
    lines = [l.rstrip("\n").split("\t") for l in open(sys.argv[1])]
    head, rows = lines[0], lines[1:]
    columns = [i for i, name in enumerate(head) if name[0] == "x"]
    rows = [r for r in rows if int(r[2]) in CONSIDERED[r[1]]]
    name = np.array([r[0] for r in rows])
    voice = np.array([r[1] for r in rows])
    order = np.array([int(r[2]) for r in rows])
    number = lambda i: np.array([float(r[i]) for r in rows])
    error = np.maximum(np.abs(np.log(number(5) / number(3))), np.abs(np.log(number(6) / number(4))))
    good = (error <= 0.1).astype(float)
    away = order - np.array([USUAL[v] for v in voice])
    x = np.column_stack([np.ones(len(rows))] + [number(i) for i in columns] + [away, away**2])
    talker = np.array([n[:3] for n in name])
    part = {t: i % 5 for i, t in enumerate(sorted(set(talker)))}
    parts = np.array([part[t] for t in talker])
    p = np.empty(len(rows))
    for k in range(5):
        p[parts == k] = 1 / (1 + np.exp(-x[parts == k] @ fit(x[parts != k], good[parts != k])))

    print("probability said, and share of values that are right:")
    for lo in np.arange(0, 1, 0.1):
        some = (p >= lo) & (p < lo + 0.1)
        print(f"  {lo:.1f} to {lo + 0.1:.1f}: {good[some].mean():.2f}  ({some.sum()})")

    def choose(keys, score):
        """The order with the best mean score within each group; the errors of its members at that order."""
        groups = defaultdict(lambda: defaultdict(list))
        for i, key in enumerate(keys):
            groups[key][order[i]].append(i)
        chosen = []
        for by_order in groups.values():
            most = max(len(v) for v in by_order.values())
            best = max((v for v in by_order.values() if len(v) == most), key=lambda v: np.mean(score[v]))
            chosen += best
        return np.array(chosen)

    # An order whose values no neighbour confirms (within 5 %) is probably on the wrong peaks.
    place = {(n, o): i for i, (n, o) in enumerate(zip(name, order))}
    values = np.log(np.column_stack([number(5), number(6)]))
    alone = np.array([
        not any((n, o + d) in place and np.abs(values[place[n, o + d]] - values[i]).max() < 0.05 for d in (-1, 1))
        for i, (n, o) in enumerate(zip(name, order))
    ])
    print(f"alone: {alone.mean():.2f} of all; right {good[alone].mean():.2f}, others {good[~alone].mean():.2f}")

    print("share of values more than 10 % off, by how the order is chosen:")
    ways = {
        "the free-speech default, 13": [i for i in range(len(rows)) if order[i] == 13],
        "usual for the voice (12, 10, 9)": [i for i in range(len(rows)) if away[i] == 0],
        "suggested for each vowel by itself": choose(name, p),
        "suggested for each talker": choose(talker, p),
        "the same, less 0.3 if alone, vowel": choose(name, p - 0.3 * alone),
        "the same, less 0.3 if alone, talker": choose(talker, p - 0.3 * alone),
        "best for each talker, by the truth": choose(talker, good - 0.01 * error),
        "best for each vowel, by the truth": choose(name, -error),
    }
    for way, some in ways.items():
        some = np.array(some)
        text = "  ".join(f"{v} {100 * (1 - good[some][voice[some] == v].mean()):5.1f} %" for v in USUAL if (voice[some] == v).any())
        print(f"  {way:<36} {text}")
    w = fit(x, good)
    print("weights:", ", ".join(f"{v:.3f}" for v in w))


main()
