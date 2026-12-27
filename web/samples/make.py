#!/usr/bin/env python3
"""Makes the sample recordings from their sources: make.py <empty work folder>. See LICENSES.md.

CMU ARCTIC: the sound is unchanged; the labels are converted to TextGrid. VocalSet: a part is cut out and made louder.
Downloads are read as data only. Needs nothing but Python 3.
"""
import io
import json
import sys
import urllib.request
import wave
import zipfile
from pathlib import Path

HERE = Path(__file__).parent
WORK = Path(sys.argv[1])
ARCTIC = "http://festvox.org/cmu_arctic/cmu_arctic/cmu_us_{speaker}_arctic/{path}"
VOCALSET = "https://zenodo.org/api/records/1193957/files/VocalSet.zip/content"
VOWELS = set("aa ae ah ao aw ax ay eh er ey ih iy ow oy uh uw".split())

# Boundaries that the automatic labels have in the wrong place, moved by eye on the spectrogram:
# (speaker, sentence, label before the boundary, old time): new time.
MOVED = {
    ("slt", "a0379", "aw", 0.337): 0.42,
    ("slt", "a0379", "ow", 0.362): 0.53,
    ("bdl", "a0203", "ax", 1.39): 1.425,
    ("bdl", "a0203", "l", 1.58): 1.545,
}


def fetch(url, name):
    path = WORK / name
    if not path.exists():
        path.write_bytes(urllib.request.urlopen(url, timeout=60).read())
    return path.read_bytes()


def read_utterance(text):
    """Festival's utterance file: phones [(end, label)] and words [(end, label)], with pauses as ''."""
    items, relations, current = {}, {}, None
    for line in text.splitlines():
        if line.startswith("Relation "):
            current = relations.setdefault(line.split()[1], {})
        elif line.startswith("End_of_Relation"):
            current = None
        elif current is not None:
            node, item, up, down, after, before = map(int, line.split())
            current[node] = (item, up, down, after, before)
        elif " id _" in line:
            number, _, features = line.partition(" ")
            items[int(number)] = dict(f.strip().partition(" ")[::2] for f in features.split(" ; "))

    def in_order(relation, first):
        while first:
            item, _, down, after, _ = relation[first]
            yield item, down
            first = after

    def start(relation):
        return next(n for n, (_, up, _, _, before) in relation.items() if up == before == 0)

    segments, structure = relations["Segment"], relations["SylStructure"]
    phones = [(float(items[i]["end"]), items[i]["name"], i) for i, _ in in_order(segments, start(segments))]
    tokens = relations["Token"]  # as written, e.g. "Don't"; the word itself is "Dont"
    spelling = {word: items[token]["name"] for token, first in in_order(tokens, start(tokens)) for word, _ in in_order(tokens, first)}
    word_of = {}
    for word, syllables in in_order(structure, start(structure)):
        for _, first in in_order(structure, syllables):
            for phone, _ in in_order(structure, first):
                word_of[phone] = word
    words = []
    for end, _, phone in phones:
        word = word_of.get(phone)
        if words and words[-1][2] == word:
            words.pop()
        words.append((end, spelling[word] if word else "", word))
    return [(e, "" if p == "pau" else p) for e, p, _ in phones], [(e, w) for e, w, _ in words]


def tier(points, duration):
    """Intervals that fill the whole duration; neighbouring empty ones are joined."""
    out, start = [], 0.0
    for i, (end, label) in enumerate(points):
        end = duration if i == len(points) - 1 else min(end, duration)
        if end <= start:
            continue
        if out and not label and not out[-1][2]:
            out[-1] = (out[-1][0], end, "")
        else:
            out.append((start, end, label))
        start = end
    return out


def text_grid(duration, tiers):
    lines = ['File type = "ooTextFile"', 'Object class = "TextGrid"', "", "xmin = 0 ", f"xmax = {duration!r} ", "tiers? <exists> "]
    lines += [f"size = {len(tiers)} ", "item []: "]
    for n, (name, intervals) in enumerate(tiers.items(), 1):
        lines += [f"    item [{n}]:", '        class = "IntervalTier" ', f'        name = "{name}" ']
        lines += ["        xmin = 0 ", f"        xmax = {duration!r} ", f"        intervals: size = {len(intervals)} "]
        for k, (a, b, label) in enumerate(intervals, 1):
            lines += [f"        intervals [{k}]:", f"            xmin = {a!r} ", f"            xmax = {b!r} ", f'            text = "{label}" ']
    return "\n".join(lines) + "\n"


def arctic(speaker, sentence, out, vowels):
    sound = fetch(ARCTIC.format(speaker=speaker, path=f"wav/arctic_{sentence}.wav"), f"{speaker}_{sentence}.wav")
    labels = fetch(ARCTIC.format(speaker=speaker, path=f"festival/utts/arctic_{sentence}.utt"), f"{speaker}_{sentence}.utt")
    with wave.open(io.BytesIO(sound)) as w:
        duration = w.getnframes() / w.getframerate()
    phones, words = read_utterance(labels.decode("utf-8"))
    for (who, which, label, old), new in MOVED.items():
        if (who, which) == (speaker, sentence):
            assert (old, label) in phones, (phones, label, old)
            phones = [(new, p) if (e, p) == (old, label) else (e, p) for e, p in phones]
            words = [(new if e == old else e, w) for e, w in words]
    tiers = {"words": tier(words, duration), "phones": tier(phones, duration)}
    if vowels:
        tiers["vowels"] = tier([(e, p if p in VOWELS else "") for e, p in phones], duration)
    (HERE / f"{out}.wav").write_bytes(sound)
    (HERE / f"{out}.TextGrid").write_text(text_grid(duration, tiers), encoding="utf-8")


class Remote(io.RawIOBase):
    """A file on a server, read in parts, because the archive is 2 GB."""

    def __init__(self, url):
        self.url, self.at = url, 0
        with self.part(0, 0) as r:
            self.size = int(r.headers["Content-Range"].split("/")[1])

    def part(self, first, last):
        r = urllib.request.urlopen(urllib.request.Request(self.url, headers={"Range": f"bytes={first}-{last}"}), timeout=60)
        assert r.status == 206
        return r

    readable = seekable = lambda self: True

    def tell(self):
        return self.at

    def seek(self, offset, whence=0):
        self.at = (0, self.at, self.size)[whence] + offset
        return self.at

    def readinto(self, buffer):
        n = min(len(buffer), self.size - self.at)
        if n > 0:
            with self.part(self.at, self.at + n - 1) as r:
                buffer[:n] = r.read()
            self.at += n
        return max(n, 0)


def vocalset(member, start, end, gain, out):
    path = WORK / Path(member).name
    if not path.exists():
        with zipfile.ZipFile(io.BufferedReader(Remote(VOCALSET), 1 << 18)) as z:
            path.write_bytes(z.read(member))
    with wave.open(str(path)) as w:
        rate = w.getframerate()
        assert (w.getnchannels(), w.getsampwidth()) == (1, 2)
        w.setpos(round(start * rate))
        frames = w.readframes(round((end - start) * rate))
    louder = [gain * int.from_bytes(frames[i : i + 2], "little", signed=True) for i in range(0, len(frames), 2)]
    assert max(map(abs, louder)) < 32768
    with wave.open(str(HERE / f"{out}.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(b"".join(v.to_bytes(2, "little", signed=True) for v in louder))


arctic("slt", "a0203", "sentence_woman", False)
arctic("bdl", "a0203", "sentence_man", False)
vocalset("FULL/male4/long_tones/straight/m4_long_straight_a.wav", 0.35, 2.45, 8, "vowel")
vocalset("FULL/male11/scales/vocal_fry/m11_scales_vocal_fry_e.wav", 0.1, 1.9, 8, "creaky")
for speaker in ("slt", "clb"):
    for sentence, name in {"a0230": "land", "a0236": "hate", "a0240": "hands", "a0379": "old"}.items():
        arctic(speaker, sentence, f"batch/{speaker}_{name}", True)

files = {p.relative_to(HERE).as_posix() for p in HERE.rglob("*") if p.suffix in (".wav", ".TextGrid")}
named = set()
for entry in json.loads((HERE / "index.json").read_text()):
    for f in entry.get("files", [entry]):
        named |= {f["file"], f["textGrid"]} - {None}
assert files == named, files ^ named
