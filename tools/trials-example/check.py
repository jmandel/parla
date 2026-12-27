"""Opens the generated session as MATLAB scripts would and compares it with what was planted, measuring with Praat itself.

work/venv/bin/python -I check.py session.zip --praat <praat> --work <empty folder> [--figures <folder>]
"""

import argparse
import io
import json
import subprocess
import wave
import zipfile
from pathlib import Path

import numpy as np
from scipy.io import loadmat

SCRIPT = """\
form: "Measure"
  sentence: "Folder", ""
  integer: "Trials", "1"
endform
writeInfoLine: "trial f1 f2 f0"
for i to trials
  Read from file: folder$ + "/" + string$ (i) + ".wav"
  Rename: "s"
  Read from file: folder$ + "/" + string$ (i) + ".TextGrid"
  start = Get start time of interval: 1, 2
  end = Get end time of interval: 1, 2
  a = start + (end - start) / 4
  b = end - (end - start) / 4
  selectObject: "Sound s"
  To Formant (burg): 0.003, 5, 5500, 0.025, 50
  f1 = Get quantile: 1, a, b, "hertz", 0.5
  f2 = Get quantile: 2, a, b, "hertz", 0.5
  selectObject: "Sound s"
  To Formant (burg): 0.003, 5, 5500, 0.036, 50
  lab = Get quantile: 1, a, b, "hertz", 0.5
  selectObject: "Sound s"
  To Formant (burg): 0.003, 5, 5500, 0.036, 2749
  flat = Get quantile: 1, a, b, "hertz", 0.5
  selectObject: "Sound s"
  To Pitch (ac): 0.005, 75, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14, 400
  f0 = Get quantile: a, b, 0.5, "Hertz"
  appendInfoLine: i, " ", f1, " ", f2, " ", f0, " ", lab, " ", flat
  select all
  Remove
endfor
"""


def read(path):
    archive = zipfile.ZipFile(path)
    folder = next(n for n in archive.namelist() if n.endswith("expt.mat")).split("/")[0]
    load = lambda name: loadmat(io.BytesIO(archive.read(f"{folder}/{name}")), squeeze_me=True, struct_as_record=False)
    return load("expt.mat")["expt"], load("data.mat")["data"], json.loads(archive.read(f"{folder}/simulated.json"))["trials"]


def main():
    options = argparse.ArgumentParser()
    options.add_argument("session")
    options.add_argument("--praat", required=True)
    options.add_argument("--work", required=True)
    options.add_argument("--figures")
    options = options.parse_args()
    work = Path(options.work)
    work.mkdir(parents=True, exist_ok=True)

    expt, data, truth = read(options.session)
    count = int(expt.ntrials)
    assert len(data) == len(truth) == count == len(expt.listWords) == len(expt.shiftMags)
    for i in range(count):
        assert expt.words[int(expt.allWords[i]) - 1] == expt.listWords[i]
        assert data[i].signalIn.dtype == np.int16 and data[i].params.sr == 16000
        assert truth[i]["trial"] == i + 1
        t = truth[i]
        with wave.open(str(work / f"{i + 1}.wav"), "wb") as out:
            out.setparams((1, 2, 16000, 0, "NONE", ""))
            out.writeframes(data[i].signalIn.tobytes())
        length = len(data[i].signalIn) / 16000
        a, b = t.get("onset", length / 3), t.get("offset", length / 2)
        points = [0, max(a, 1e-4), min(b, length - 1e-4), length]
        grid = f'File type = "ooTextFile"\nObject class = "TextGrid"\n0 {length} <exists> 1 "IntervalTier" "vowel" 0 {length} 3\n'
        grid += "\n".join(f'{x} {y} "{"v" if k == 1 else ""}"' for k, (x, y) in enumerate(zip(points, points[1:])))
        (work / f"{i + 1}.TextGrid").write_text(grid)
    script = work / "measure.praat"
    script.write_text(SCRIPT)
    lines = subprocess.run(
        [options.praat, "--run", str(script), str(work.resolve()), str(count)], capture_output=True, text=True, check=True, timeout=300
    ).stdout.split("\n")[1:]
    measured = np.array([[float(x.replace("--undefined--", "nan")) for x in line.split()] for line in lines if line.strip()])

    clean = np.array([t["what"] == "" or t["what"].startswith("The recording level") for t in truth])
    planted = np.array([[t.get("f1", np.nan), t.get("f2", np.nan)] for t in truth])
    difference = measured[:, 1:3] - planted
    for name, column, limit in (("F1", 0, 50), ("F2", 1, 100)):
        d = difference[clean, column]
        print(
            f"{name}: Praat minus truth, {len(d)} trials without errors: median {np.median(d):+.1f} Hz, median size {np.median(abs(d)):.1f} Hz, "
            f"95% within {np.percentile(abs(d), 95):.0f} Hz, {np.mean(abs(d) < limit):.0%} within {limit} Hz, "
            f"r = {np.corrcoef(measured[clean, column + 1], planted[clean, column])[0, 1]:.3f}"
        )
    for name, column in (("with", 4), ("without", 5)):
        ratio = measured[clean, column] / planted[clean, 0] - 1
        print(
            f"F1 as wave_viewer measures it (order 10, 72 ms), {name} pre-emphasis: median {np.median(ratio):+.1%}, "
            f"off by more than 10%: {np.mean(abs(ratio) > 0.1):.1%} of trials, by more than 20%: {np.mean(abs(ratio) > 0.2):.1%}"
        )
    vowels, words = np.array(expt.listVowels), np.array(expt.listWords)
    phases = np.array(expt.listConds)
    length = np.array([t.get("offset", np.nan) - t.get("onset", np.nan) for t in truth])
    for word in expt.words:
        use = clean & (words == word)
        print(
            f"{word:5} {vowels[use][0]} n {use.sum()}: F1 {np.median(measured[use, 1]):.0f} sd {measured[use & (phases == 'baseline'), 1].std():.0f}, "
            f"F2 {np.median(measured[use, 2]):.0f} sd {measured[use & (phases == 'baseline'), 2].std():.0f}, F0 {np.nanmedian(measured[use, 3]):.0f}, "
            f"vowel {1000 * np.median(length[use]):.0f} ms sd {1000 * np.std(length[use]):.0f}"
        )
    centred = measured[:, 1] - np.array([np.median(measured[clean & (words == w) & (phases == "baseline"), 1]) for w in words])
    late = np.arange(count)
    for name, use in (
        ("last 30 of hold", (phases == "hold") & (late >= np.flatnonzero(phases == "hold")[-1] - 29)),
        ("last 30 of washout", late >= count - 30),
    ):
        print(f"F1 against baseline, {name}: {np.median(centred[use & clean]):+.0f} Hz")
    worst = np.argsort(-abs(difference[:, 0]) * clean)[:8]
    print("largest F1 differences:", [(int(i) + 1, words[i], round(difference[i, 0])) for i in worst])
    peaks = np.array([abs(d.signalIn.astype(float)).max() / 32768 for d in data])
    print(f"peak level: median {np.median(peaks):.2f}, range {peaks.min():.4f} to {peaks.max():.2f}")

    if options.figures:
        import matplotlib

        matplotlib.use("Agg")
        import matplotlib.pyplot as plt

        folder = Path(options.figures)
        folder.mkdir(parents=True, exist_ok=True)

        def sheet(numbers, name):
            rows = -(-len(numbers) // 4)
            figure, axes = plt.subplots(rows, 4, figsize=(20, 3.4 * rows), squeeze=False)
            for axis in axes.flat[len(numbers) :]:
                axis.axis("off")
            for axis, n in zip(axes.flat, numbers):
                x = data[n - 1].signalIn / 32768 + 1e-9
                axis.specgram(np.diff(x, prepend=0), NFFT=128, Fs=16000, noverlap=112, pad_to=512, cmap="Greys", vmin=-130, vmax=-60)
                axis.set_ylim(0, 5000)
                t = truth[n - 1]
                if "onset" in t:
                    axis.plot([t["onset"], t["offset"]], [t["f1"]] * 2, "b-", lw=1)
                    axis.plot([t["onset"], t["offset"]], [t["f2"]] * 2, "b--", lw=1)
                    axis.axvline(t["onset"], color="k", lw=0.7)
                    axis.axvline(t["offset"], color="k", lw=0.7)
                axis.set_title(f"{n} {words[n - 1]}: {t['what'][:52]}", fontsize=9)
            figure.tight_layout()
            figure.savefig(folder / name, dpi=70)

        sheet([i + 1 for i in range(count) if not clean[i]] + [155], "errors.png")
        sheet([int(n) for n in np.linspace(1, count, 40).astype(int) if clean[n - 1]][:16], "clean.png")
        figure, axis = plt.subplots(figsize=(14, 5))
        for word, mark in zip(expt.words, "osx^v"):
            use = clean & (words == word)
            axis.plot(late[use] + 1, measured[use, 1], mark, ms=4, label=word)
        axis.legend()
        figure.savefig(folder / "f1.png", dpi=70)


if __name__ == "__main__":
    main()
