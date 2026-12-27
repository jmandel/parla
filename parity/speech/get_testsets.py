"""Fetch the test recordings and write one folder of 16 kHz WAV files per set, with sets.json beside them.

usage: get_testsets.py WORKDIR     (needs numpy, scipy, soundfile, openpyxl; about 1 GB while it runs)

Nothing fetched here goes into git. Licences and what each set can and cannot show: docs/speech-models.md.
"""
import bz2, hashlib, io, json, random, re, sys, tarfile, time, urllib.parse, urllib.request, zipfile
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

WORK = Path(sys.argv[1]).resolve()
OUT, DL = WORK / "sets", WORK / "dl"
RATE = 16000
rng = random.Random(20261227)


def get(url, tries=5):
    for k in range(tries):
        try:
            return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"}), timeout=120)
        except Exception as e:
            if k == tries - 1:
                raise
            wait = getattr(e, "headers", None) and e.headers.get("Retry-After")
            time.sleep(min(600, int(wait) if wait and wait.isdigit() else 10 * 2**k))


def fetch(url, name):
    p = DL / name
    if not p.exists():
        DL.mkdir(parents=True, exist_ok=True)
        with get(url) as r, open(p.with_suffix(".part"), "wb") as f:
            while b := r.read(1 << 20):
                f.write(b)
        p.with_suffix(".part").rename(p)
    return p


def mono16k(x, rate):
    x = np.asarray(x, dtype=np.float64)
    if x.ndim > 1:
        x = x.mean(axis=1)
    if rate != RATE:
        g = np.gcd(rate, RATE)
        x = resample_poly(x, RATE // g, rate // g)
    return x


def save(name, key, x):
    p = OUT / name / f"{key}.wav"
    p.parent.mkdir(parents=True, exist_ok=True)
    sf.write(p, np.clip(x, -1, 1), RATE, subtype="PCM_16")
    return f"{name}/{key}.wav"


def timit():
    """160 read sentences, 16 speakers; words and phones with times checked by people."""
    z = zipfile.ZipFile(fetch("https://raw.githubusercontent.com/nltk/nltk_data/gh-pages/packages/corpora/timit.zip", "timit.zip"))
    items = []
    for n in sorted(z.namelist()):
        if not re.search(r"dr\d-\w+/s[aix]\d+\.wav$", n):
            continue
        spk, utt = n[:-4].split("/")[-2:]
        x, r = sf.read(io.BytesIO(z.read(n)))
        text = z.read(n[:-4] + ".txt").decode().split(None, 2)[2].strip()
        tiers = {}
        for ext, tier in ((".wrd", "words"), (".phn", "phones")):
            rows = [l.split() for l in z.read(n[:-4] + ext).decode().split("\n") if l.strip()]
            tiers[tier] = [[l, int(a) / RATE, int(b) / RATE] for a, b, l in rows]
        key = f"{spk}-{utt}"
        items.append(dict(file=save("timit", key, mono16k(x, r)), text=text, speaker=spk, **tiers))
    return items


def ked():
    """452 read sentences, one speaker; phone labels set by hand (lab.hand)."""
    t = tarfile.open(fetch("http://festvox.org/examples/cstr_us_ked_timit/packed/cmu_us_ked_timit.tar.bz2", "cmu_us_ked_timit.tar.bz2"))
    data = {m.name.split("cmu_us_ked_timit/", 1)[1]: t.extractfile(m).read() for m in t if m.isfile() and re.search(r"/(wav|lab\.hand)/kdt_\d+|/etc/.*\.data$", m.name)}
    prompts = next(v for k, v in data.items() if k.endswith(".data")).decode()
    items = []
    for key, text in re.findall(r'\(\s*(kdt_\d+)\s+"(.*?)"\s*\)', prompts):
        lab = data.get(f"lab.hand/{key}.lab")
        if lab is None or f"wav/{key}.wav" not in data:
            continue
        x, r = sf.read(io.BytesIO(data[f"wav/{key}.wav"]))
        phones, t0 = [], 0.0
        for l in lab.decode().split("#\n", 1)[1].splitlines():
            f = l.split()
            if len(f) >= 3:
                phones.append([f[2], t0, float(f[0])])
                t0 = float(f[0])
        items.append(dict(file=save("ked", key, mono16k(x, r)), text=text, speaker="ked", phones=phones))
    return items


HVD = dict(ae="had", ah="hod", aw="hawed", eh="head", er="heard", ei="hayed", ih="hid", iy="heed", oa="hoed", oo="hood", uh="hud", uw="who'd")


def hvd():
    """12 words h_d of Hillenbrand and others 1995: 1668 recordings, 139 speakers; vowel edges marked by people."""
    z = zipfile.ZipFile(fetch("https://raw.githubusercontent.com/santiagobarreda/hillenbrand_et_al_1995/HEAD/h95-alldata.zip", "h95-alldata.zip"))
    times = {}
    for l in z.read(next(n for n in z.namelist() if n.endswith("timedata.dat"))).decode().splitlines():
        f = l.split()
        if len(f) >= 3 and re.fullmatch(r"[mwbg]\d\d[a-z]{2}", f[0]):
            times[f[0]] = (float(f[1]) / 1000, float(f[2]) / 1000)
    items = []
    for part in ("men", "women", "kids"):
        zz = zipfile.ZipFile(io.BytesIO(z.read(next(n for n in z.namelist() if n.endswith(part + ".zip")))))
        for n in sorted(zz.namelist()):
            key = n.split("/")[-1][:-4].lower()
            if not re.fullmatch(r"[mwbg]\d\d[a-z]{2}", key):
                continue
            x, r = sf.read(io.BytesIO(zz.read(n)))
            t = times.get(key)
            items.append(dict(file=save("hvd", key, mono16k(x, r)), text=HVD[key[3:]], speaker=key[:3], vowel=t and list(t)))
    return items


def commands(per_word=12):
    """Speech Commands v0.02, its test speakers: single words, many microphones and rooms."""
    keep, full = {}, WORK / "sets" / "commands"
    def is_test(name):  # the corpus' own rule for its test speakers
        h = int(hashlib.sha1(re.sub(r"_nohash_.*$", "", name).encode()).hexdigest(), 16) % (2**27) * (100.0 / (2**27 - 1))
        return 10 <= h < 20
    with get("http://download.tensorflow.org/data/speech_commands_v0.02.tar.gz") as r, tarfile.open(fileobj=r, mode="r|gz") as t:
        for m in t:
            p = m.name.lstrip("./").split("/")
            if len(p) == 2 and p[1].endswith(".wav") and not p[0].startswith("_") and is_test(p[1]):
                keep.setdefault(p[0], []).append((hashlib.md5(m.name.encode()).hexdigest(), p[1], t.extractfile(m).read()))
                keep[p[0]] = sorted(keep[p[0]])[:per_word]
    items = []
    for w in sorted(keep):
        for _, n, b in keep[w]:
            x, r = sf.read(io.BytesIO(b))
            items.append(dict(file=save("commands", f"{w}-{n[:-4]}", mono16k(x, r)), text=w, speaker=n.split("_")[0]))
    return items


def edacc(per_accent=8, files=10):
    """Conversation between two people, many accents; whole turns of 3 to 40 words without marked overlap.
    Whole files, one after the other with pauses: the service for single rows refuses that many requests (429)."""
    import pyarrow.parquet as pq
    listing = json.load(get("https://huggingface.co/api/datasets/edinburghcstr/edacc/tree/main/data"))
    pool = {}
    for path in [f["path"] for f in listing if "/test-" in f["path"]][:files]:
        local = fetch(f"https://huggingface.co/datasets/edinburghcstr/edacc/resolve/main/{path}", Path(path).name)
        for batch in pq.ParquetFile(local).iter_batches(64):
            for r in batch.to_pylist():
                if "<" in r["text"] or not 3 <= len(r["text"].split()) <= 40:
                    continue
                got = pool.setdefault(r["accent"], [])
                # The first three of each speaker, so that a few talkative ones do not fill an accent.
                if len(got) < per_accent and sum(g[0] == r["speaker"] for g in got) < 3:
                    x, rate = sf.read(io.BytesIO(r["audio"]["bytes"]))
                    got.append((r["speaker"], r["text"], mono16k(x, rate)))
        local.unlink()
        print({a: len(g) for a, g in pool.items()}, flush=True)
        time.sleep(20)
    items = []
    for a in sorted(pool):
        for k, (spk, text, x) in enumerate(pool[a]):
            items.append(dict(file=save("edacc", f"{re.sub(r'[^A-Za-z]+', '-', a)}-{k}", x), text=text, speaker=spk, accent=a))
    return items


CAPEV = ["The blue spot is on the key again.", "How hard did he hit him?", "We were away a year ago.",
         "We eat eggs every Easter.", "My mama makes lemon muffins.", "Peter will keep at the peak."]


def pvqd(n=40):
    """The n least periodic (lowest CPPS) of the 296 voices of a voice clinic: two held vowels, then six fixed sentences, whole files.
    From the folder that the corpus' author offers for downloading everything; the ratings are not in it, hence CPPS."""
    import os, subprocess
    share = "yj4o8zzxt45e8yqleqpwlbb69jo25kq5"
    names = {}
    for page in range(1, 40):
        html = get(f"https://app.box.com/s/{share}?page={page}").read().decode()
        d = json.loads(re.search(r"Box\.postStreamData = (\{.*?\});\s*</script>", html, re.S).group(1))
        new = {i["typedID"]: i["name"] for i in d["/app-api/enduserapp/shared-folder"]["items"]}
        if set(new) <= set(names):
            break
        names |= new
    d = DL / "pvqd"
    d.mkdir(parents=True, exist_ok=True)
    for k, f in names.items():
        fetch(f"https://app.box.com/index.php?rm=box_download_shared_file&shared_name={share}&file_id={k}", "pvqd/" + re.sub(r"[^A-Za-z0-9]", "", f[:-4]).lower() + ".wav")
    r = subprocess.run([os.environ["PRAAT"], "--run", str(Path(__file__).with_name("cpps.praat")), str(d)], capture_output=True, text=True, check=True)
    cpps = sorted((float(v), k) for k, v in (l.split("\t") for l in r.stdout.splitlines()) if v[0].isdigit())
    print("CPPS quartiles", np.percentile([c for c, _ in cpps], [0, 25, 50, 75, 100]))
    items = []
    for c, f in cpps[:n]:
        x, r = sf.read(d / f)
        items.append(dict(file=save("pvqd_whole", f[:-4], mono16k(x, r)), text=" ".join(CAPEV), speaker=f[:-4], cpps=c))
    return items


def noisy(items):
    """The TIMIT sentences in babble (six other test speakers at once) at 5 dB."""
    r = np.random.default_rng(1)
    clean = {i["file"]: sf.read(OUT / i["file"])[0] for i in items}
    out = []
    for i in items:
        x = clean[i["file"]]
        others = [k for k in clean if k.split("/")[1].split("-")[:2] != i["file"].split("/")[1].split("-")[:2]]
        b = np.zeros(len(x))
        for k in r.choice(others, 6, replace=False):
            y = clean[k] / np.sqrt(np.mean(clean[k] ** 2))
            b += np.resize(np.roll(y, r.integers(len(y))), len(x))
        b *= np.sqrt(np.mean(x**2) / np.mean(b**2)) * 10 ** (-5 / 20)
        y = x + b
        y *= min(1, 0.95 / np.abs(y).max())
        out.append({**i, "file": save("babble", i["file"].split("/")[1][:-4], y)})
    return out


if __name__ == "__main__":
    index = OUT / "sets.json"
    sets = json.loads(index.read_text()) if index.exists() else {}
    for name, make in dict(timit=timit, ked=ked, hvd=hvd, pvqd_whole=pvqd, edacc=edacc, commands=commands).items():
        if name not in sets:
            print(name, end=" ", flush=True)
            sets[name] = make()
            print(len(sets[name]), flush=True)
            index.write_text(json.dumps(sets))
    if "babble" not in sets:
        sets["babble"] = noisy(sets["timit"])
        index.write_text(json.dumps(sets))
    for k, v in sets.items():
        print(k, len(v), round(sum(sf.info(OUT / i["file"]).duration for i in v)), "s")
