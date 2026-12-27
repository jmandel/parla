#!/usr/bin/env python3
"""Fits the weights in src/edges.rs: where the edges of a vowel are, among all moments before or after its loudest part.

    hillenbrand contours FOLDER > contours.tsv        (examples/hillenbrand.rs)
    python3 fit/edges.py contours.tsv

One linear score per edge; the edge's probability is the exponential of the score, divided by the sum over all moments
(a conditional logit). Reported for talkers that were left out (5 parts, divided by talker), then fitted on all.
"""
import sys
import numpy as np
from scipy.optimize import minimize

STEP = 0.002
REACH = 250  # frames
# Means over these stretches (frames) beside the edge, before and after it.
PARTS = [(-25, -10), (-10, -3), (-3, 0), (0, 3), (3, 10), (10, 25)]
NAMES = ["low", "middle", "upper", "high", "voicing"]


def read(path):
    tokens = []
    for line in open(path):
        if line.startswith("#"):
            cells = line.rstrip("\n").split("\t")
            tokens.append((cells[1], [float(x) for x in cells[2:]], []))
        else:
            tokens[-1][2].append([float(x) for x in line.split("\t")])
    # The files are cut close to the vowel; in an experiment there is quiet on both sides. So add half a second of the quietest
    # tenth of each file, in random order.
    random = np.random.default_rng(1)
    padded = []
    for name, times, rows in tokens:
        c = np.array(rows)
        if len(c) > 50:
            quiet = c[np.argsort(c[:, 0])[: len(c) // 10]]
            before, after = (quiet[random.integers(len(quiet), size=250)] for _ in range(2))
            before[:, 5] = after[:, 5] = 0
            padded.append((name, [times[0] + 0.5, times[1] + 0.5] + [t + 0.5 for t in times[2:]], np.vstack([before, c, after])))
    return padded


def nucleus(c):
    """The loudest voiced moment above 400 Hz, over 50 ms."""
    level = np.maximum(c[:, 2], c[:, 3])
    smooth = np.convolve(level, np.ones(25) / 25, "same")
    voiced = c[:, 5] > 0
    return int(np.argmax(np.where(voiced, smooth, -1e9))) if voiced.any() else int(np.argmax(smooth))


def candidates(c, top, side):
    """Features of every moment on one side of the nucleus. side = -1: onset, 1: offset; "before" is always outside the vowel."""
    around = slice(max(0, top - 25), top + 25)
    x = np.empty((len(c), 5))
    for k, column in enumerate((1, 2, 3, 4)):
        x[:, k] = np.clip(c[:, column] - c[around, column].max(), -25, 5) / 10
    x[:, 4] = c[:, 5]
    total = np.vstack([np.zeros(5), np.cumsum(x, 0)])
    n = len(c)
    at = np.arange(max(1, top - REACH), top - 5) if side < 0 else np.arange(top + 5, min(n - 1, top + REACH))
    f = []
    for a, b in PARTS:
        lo, hi = (at + a, at + b) if side < 0 else (at - b, at - a)
        lo, hi = np.clip(lo, 0, n - 1), np.clip(hi, 1, n)
        hi = np.maximum(hi, lo + 1)
        f.append((total[hi] - total[lo]) / (hi - lo)[:, None])
    # The deepest dip above 400 Hz between here and the nucleus: a vowel has none.
    level = np.maximum(x[:, 1], x[:, 2])
    if side < 0:
        dip = np.minimum.accumulate(level[: top + 1][::-1])[::-1][at]
    else:
        dip = np.minimum.accumulate(level[top:])[at - top]
    f.append(dip[:, None])
    f.append(np.minimum(np.abs(at - top) * STEP, 0.1)[:, None] * 10)
    return at, np.hstack(f)


def fit(items, penalty=1e-3):
    size = items[0][1].shape[1]

    def loss(w):
        total, gradient = 0.0, np.zeros(size)
        for _, f, target in items:
            s = f @ w
            s -= s.max()
            p = np.exp(s)
            z = p.sum()
            p /= z
            total -= target @ (s - np.log(z))
            gradient -= (target - p) @ f
        n = len(items)
        return total / n + penalty * w @ w, gradient / n + 2 * penalty * w

    return minimize(loss, np.zeros(size), jac=True, method="L-BFGS-B", options={"maxiter": 400}).x


def report(name, errors):
    e = 1000 * np.array(errors)
    size = np.abs(e)
    print(f"  {name:<28} bias {np.median(e):6.1f}  median {np.median(size):5.1f}  90 % {np.percentile(size, 90):6.1f} ms  within 20 ms {100 * np.mean(size <= 20):5.1f} %")


def main():
    tokens = read(sys.argv[1])
    talkers = sorted({name[:3] for name, _, _ in tokens})
    part = {t: i % 5 for i, t in enumerate(talkers)}
    print(f"{len(tokens)} vowels of {len(talkers)} talkers")
    for which, side in (("onset", -1), ("offset", 1)):
        items = []
        for name, times, c in tokens:
            truth = times[0 if side < 0 else 1] / STEP
            at, f = candidates(c, nucleus(c), side)
            if len(at) < 10 or not at[0] <= truth <= at[-1]:
                continue
            # The hand marks are good to a few ms.
            target = np.exp(-0.5 * ((at - truth) / 2.0) ** 2)
            items.append((name, f, target / target.sum(), at, truth))
        print(f"{which}: {len(items)} usable")
        errors, sure = [], []
        for k in range(5):
            w = fit([i[:3] for i in items if part[i[0][:3]] != k])
            for name, f, _, at, truth in items:
                if part[name[:3]] == k:
                    p = np.exp(f @ w - (f @ w).max())
                    p /= p.sum()
                    best = int(np.argmax(np.convolve(p, np.ones(3), "same")))
                    errors.append((at[best] - truth) * STEP)
                    sure.append(p[max(0, best - 5) : best + 6].sum())
        report("talkers left out", errors)
        order = np.argsort(sure)
        for name, some in (("  least sure 10 %", order[: len(order) // 10]), ("  the others", order[len(order) // 10 :])):
            report(name, np.array(errors)[some])
        column = 0 if side < 0 else 1
        for k, name in enumerate(("threshold", "threshold, 6 dB louder", "threshold, 6 dB softer", "present src/edges.rs")):
            report(name, [t[1][2 + 2 * k + column] - t[1][column] for t in tokens])
        w = fit([i[:3] for i in items])
        print("  weights:", ", ".join(f"{x:.3f}" for x in w))


main()
