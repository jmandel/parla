"""Generates the example session of the Trials page: one simulated participant of an altered-auditory-feedback experiment.

A speech synthesiser says every word anew for every trial, so no two trials are the same recording. On top of its own variation come
slow drifts of pitch, level, tempo and formants, an adaptation to the F1 shift, a room, and planted errors. Formants are changed with
a time-varying filter that cancels the resonance found by linear prediction and puts one at the new frequency, so pitch, duration and
the rest of the spectrum stay as they were.

  uv venv work/venv && uv pip install --python work/venv/bin/python -r requirements.txt
  work/venv/bin/python -I generate.py --voices work/voices --out ../../web/samples/session.zip

--voices holds the .onnx and .onnx.json files of the voices, from revision 6992629d of
https://huggingface.co/rhasspy/piper-voices (checksums below). --voice, --seed and --compensation make other sessions than the example.
"""

import argparse
import hashlib
import io
import json
import warnings
import zipfile
from pathlib import Path

import numpy as np
import onnxruntime as ort
import parselmouth
from parselmouth.praat import call
from scipy.io import savemat
from scipy.signal import butter, fftconvolve, lfilter, resample_poly, sosfilt, sosfiltfilt

SEED = 20261226
RATE = 16000
PARTICIPANT = "sp01"
NORMAN = "b9739443232a80a59c7d18810dd856899bf16a7964725f5ab81ea49b1351cb71"
KRISTIN = "5849957f929cbf720c258f8458692d6103fff2f0e3d3b19c8259474bb06a18d4"
JOHN = "789c6c875726e627ddee93d51d8727859abe9c091c3d141591f4b83c2072e988"
LJSPEECH = "5d4f08ba6a2a48c44592eed3ce56bf85e9de3dd4e20df90541ae68a8310c029a"
# Quality and checksum; what to put between the words of a list and after it, so that each is said by itself; tempo; kind of voice.
VOICES = {
    "ljspeech": ("high", LJSPEECH, ", ", ", bˈɛd.", (1.15, 1.45), "female"),
    "kristin": ("medium", KRISTIN, ". ", ".", (1.05, 1.35), "female"),
    "john": ("medium", JOHN, ". ", ".", (1.1, 1.45), "male"),
    "norman": ("medium", NORMAN, ". ", ".", (1.0, 1.2), "male"),
}
CEILINGS = {"female": (5000, 5250, 5500, 5750, 6000), "male": (4500, 4750, 5000, 5250, 5500)}
# These voices say /æ/ as in "bad" only if asked for [a].
PHONEMES = {"bed": "bˈɛd", "dead": "dˈɛd", "head": "hˈɛd", "bad": "bˈad", "bid": "bˈɪd"}
WORDS = {"bed": "eh", "dead": "eh", "head": "eh", "bad": "ae", "bid": "ih"}
BLOCK = list(WORDS) * 3
PHASES = [("baseline", 3), ("ramp", 2), ("hold", 7), ("washout", 4)]  # in blocks
SHIFT = 125.0  # mel, F1 up
TRIALS = len(BLOCK) * sum(n for _, n in PHASES)


def mel(f):
    return 1127.01048 * np.log(1 + np.asarray(f) / 700)


def hertz(m):
    return 700 * (np.exp(np.asarray(m) / 1127.01048) - 1)


# ---------------------------------------------------------------- voice


class Voice:
    def __init__(self, folder, name):
        quality, checksum, self.between, self.after, self.tempo, self.gender = VOICES[name]
        path = Path(folder) / f"en_US-{name}-{quality}.onnx"
        if hashlib.sha256(path.read_bytes()).hexdigest() != checksum:
            raise SystemExit(f"{path} is not the expected version")
        options = ort.SessionOptions()
        options.intra_op_num_threads = 1  # with several threads the random numbers differ between runs
        options.inter_op_num_threads = 1
        self.session = ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])
        self.symbols = json.loads(Path(f"{path}.json").read_text())["phoneme_id_map"]

    def say(self, phonemes, tempo=1.2, variation=0.667):
        ids = [1, 0]
        for symbol in phonemes:
            ids += self.symbols[symbol] + [0]
        ids.append(2)
        sound = self.session.run(
            None,
            {
                "input": np.array([ids], np.int64),
                "input_lengths": np.array([len(ids)], np.int64),
                "scales": np.array([variation, tempo, 0.8], np.float32),
            },
        )[0].squeeze()
        return resample_poly(sound.astype(float), 320, 441)


def pieces(sound, gap=0.07):
    """The stretches between pauses."""
    level = np.sqrt(np.convolve(sound**2, np.ones(160) / 160, "same"))
    loud = np.flatnonzero(level > 0.02 * level.max())
    breaks = np.flatnonzero(np.diff(loud) > gap * RATE)
    starts, ends = np.r_[loud[0], loud[breaks + 1]], np.r_[loud[breaks], loud[-1]]
    return [(a, b) for a, b in zip(starts, ends) if b - a > 0.08 * RATE]


warnings.filterwarnings("ignore", "All-NaN slice")  # a frame without formants is filled from its neighbours


def vowel_edges(sound):
    """First and last sample of the vowel. It begins where the voice does. It ends where the energy above 1 kHz falls, that is, where the
    tongue closes for the /d/; the murmur during the closure does not belong to it."""

    def level(low, high):
        band = sosfiltfilt(butter(4, [low, high], "bandpass", fs=RATE, output="sos"), sound)
        width = np.hanning(int(0.008 * RATE))
        return 10 * np.log10(np.convolve(band**2, width / width.sum(), "same") + 1e-12)

    def stretch(inside, gap):
        """The run of True around the peak, over gaps of at most so many seconds."""
        at = np.flatnonzero(inside)
        breaks = np.flatnonzero(np.diff(at) > gap * RATE)
        for a, b in zip(np.r_[at[0], at[breaks + 1]], np.r_[at[breaks], at[-1]]):
            if a <= peak <= b:
                return a, b
        return None

    whole, upper, lower = level(300, 4000), level(1000, 5000), level(60, 500)
    peak = int(np.argmax(whole))
    loud = stretch(whole > whole[peak] - 21, 0.02)
    # A low floor, since voices end words with pitches down to 50 Hz.
    pitch = parselmouth.Sound(sound, RATE).to_pitch_ac(time_step=0.002, pitch_floor=50, pitch_ceiling=350, voicing_threshold=0.4)
    voiced = np.interp(np.arange(len(sound)) / RATE, pitch.xs(), (pitch.selected_array["frequency"] > 0).astype(float)) > 0.5
    voiced = stretch(voiced, 0.04) if voiced.any() else None
    if voiced is None:
        return None
    start = max(loud[0], voiced[0])
    # The breath of an /h/ may look periodic, but it has little energy at the bottom.
    low = lower[start : loud[1] + 1]
    start += int(np.flatnonzero(low > np.median(low) - 9)[0])
    high = upper[start : loud[1] + 1]
    return start, start + int(np.flatnonzero(high > np.median(high) - 15)[-1])


def formant_tracks(sound, start, end, ceilings):
    """F1 and F2 per sample, and their bandwidths: the middle one of five analyses with different ceilings, smoothed.
    None if the analyses disagree."""
    grid = np.arange(start / RATE, end / RATE, 0.005)
    found, widths = [], []
    for ceiling in ceilings:
        analysis = parselmouth.Sound(sound, RATE).to_formant_burg(
            time_step=0.005, max_number_of_formants=5, maximum_formant=ceiling, window_length=0.025
        )
        found.append([[analysis.get_value_at_time(n, t) for t in grid] for n in (1, 2)])
        widths.append([[analysis.get_bandwidth_at_time(n, t) for t in grid] for n in (1, 2)])
    found = np.array(found)
    if len(grid) < 12 or np.isnan(found).any(axis=0).mean() > 0.1:
        return None
    middle = slice(len(grid) // 4, -(len(grid) // 4))
    apart = np.sort(np.abs(found - np.nanmedian(found, axis=0)), axis=0)[3]  # four of the five agree
    if (np.nanmean(apart[:, middle], axis=1) > (35, 90)).any():
        return None
    tracks = []
    for values in np.nanmedian(found, axis=0):
        good = ~np.isnan(values)
        values = np.interp(grid, grid[good], values[good])
        values = np.array([np.median(values[max(0, i - 3) : i + 4]) for i in range(len(values))])
        values = np.convolve(np.pad(values, 2, "edge"), np.ones(5) / 5, "valid")
        tracks.append(np.interp(np.arange(len(sound)) / RATE, grid, values))
    return np.array(tracks), np.clip(np.nanmedian(widths, axis=(0, 2)), (50, 80), (160, 260))


def move_formant(sound, old, new, bandwidth):
    """A pair of zeros on the old resonance and a pair of poles on the new one, for each sample; gain 1 at 0 Hz as in a vocal tract."""
    radius = np.exp(-np.pi * bandwidth / RATE)
    a, b = -2 * radius * np.cos(2 * np.pi * old / RATE), -2 * radius * np.cos(2 * np.pi * new / RATE)
    square = radius**2
    gain = (1 + b + square) / (1 + a + square)
    out, x1, x2, y1, y2 = np.empty(len(sound)), 0.0, 0.0, 0.0, 0.0
    for i, (x, p, q, g) in enumerate(zip(sound.tolist(), a.tolist(), b.tolist(), gain.tolist())):
        x *= g
        y = x + p * x1 + square * x2 - q * y1 - square * y2
        out[i], x2, x1, y2, y1 = y, x1, x, y1, y
    return out


def window(length, start, end, ramp):
    """1 from start to end, with cosine flanks outside."""
    at = np.arange(length)
    rise = np.clip((at - start + ramp) / ramp, 0, 1)
    fall = np.clip((end + ramp - at) / ramp, 0, 1)
    return 0.5 - 0.5 * np.cos(np.pi * np.minimum(rise, fall))


def change_pitch(sound, start, end, factor, creak, rng):
    manipulation = call(parselmouth.Sound(sound, RATE), "To Manipulation", 0.01, 70, 350)
    tier = call(manipulation, "Extract pitch tier")
    call(tier, "Multiply frequencies", 0, len(sound) / RATE, factor)
    if creak:
        begin, stop = (start + 0.55 * (end - start)) / RATE, end / RATE
        call(tier, "Remove points between", begin, len(sound) / RATE)
        at = begin
        while at < stop + 0.03:
            pitch = (75 - 25 * (at - begin) / (stop - begin)) * np.exp(rng.normal(0, 0.12))
            call(tier, "Add point", at, pitch)
            at += 0.8 / pitch
    call([manipulation, tier], "Replace pitch tier")
    out = call(manipulation, "Get resynthesis (overlap-add)").values[0]
    return np.pad(out, (0, max(0, len(sound) - len(out))))[: len(sound)]


# ---------------------------------------------------------------- takes


def middle(values, edges):
    a, b = edges
    return float(np.median(values[a + (b - a) // 4 : b - (b - a) // 4 + 1]))


def formants(take):
    return np.array([middle(track, take["edges"]) for track in take["tracks"]])


def collect(voice, rng, wanted):
    """Different takes of each word, cut from lists that the voice reads."""
    takes = {word: [] for word in wanted}
    tried, slips = 0, 0
    while True:
        if all(len(takes[w]) >= n for w, n in wanted.items()):
            # Now and then the voice says another vowel than it should. Such slips would be errors that nobody planted.
            usual = {w: np.median([formants(t) for t in found], axis=0) for w, found in takes.items()}
            for word, found in takes.items():
                right = [t for t in found if (np.abs(np.log(formants(t) / usual[word])) < (0.16, 0.12)).all()]
                slips += len(found) - len(right)
                takes[word] = right
            if all(len(takes[w]) >= n for w, n in wanted.items()):
                break
        tried += 1
        if tried > 600:
            raise SystemExit(f"This voice does not say the words well enough: { ({w: len(t) for w, t in takes.items()}) }")
        missing = [w for w, n in wanted.items() if len(takes[w]) < n]
        words = [str(w) for w in rng.choice(missing, 5)]
        sound = voice.say(voice.between.join(PHONEMES[w] for w in words) + voice.after, tempo=float(rng.uniform(*voice.tempo)))
        parts = pieces(sound)
        if len(parts) != (5 if voice.after == "." else 6):  # words run together, or one came in two parts
            continue
        for word, (a, b) in zip(words, parts):
            if len(takes[word]) >= wanted[word]:
                continue
            cut = sound[max(0, a - 1100) : b + 480].copy()  # an /h/ begins softly
            cut *= window(len(cut), 160, len(cut) - 160, 160)
            edges = vowel_edges(cut)
            if edges is None or not 0.08 < (edges[1] - edges[0]) / RATE < 0.45:
                continue
            found = formant_tracks(cut, *edges, CEILINGS[voice.gender])
            if found is None:
                continue
            takes[word].append({"sound": cut, "edges": edges, "tracks": found[0], "bandwidths": found[1]})
    print("lists read:", tried, "slips dropped:", slips, {w: len(t) for w, t in takes.items()})
    return takes


def render(take, f1, f2, pitch, creak, ceilings, rng):
    """The take with the given formants at the middle of the vowel, their tracks, and how far from them the formants
    are found again in the result: below 1 is good."""
    start, end = take["edges"]
    sound = change_pitch(take["sound"], start, end, pitch, creak, rng)
    weight = window(len(sound), start - 0.02 * RATE, end + 0.02 * RATE, 0.02 * RATE)
    tracks = []
    for track, target, bandwidth in zip(take["tracks"], (f1, f2), take["bandwidths"]):
        new = track + weight * (target - middle(track, take["edges"]))
        sound = move_formant(sound, track, new, bandwidth)
        tracks.append(new)
    miss = 0.0
    if not creak:
        found = formant_tracks(sound, start, end, ceilings)
        again = [np.inf, np.inf] if found is None else [middle(track, take["edges"]) for track in found[0]]
        miss = max(abs(again[0] - f1) / 40, abs(again[1] - f2) / 90)
    return sound, np.array(tracks), miss


# ---------------------------------------------------------------- noises


def wander(rng, length, memory):
    """Slow drift with standard deviation 1."""
    values = [rng.normal()]
    for _ in range(length - 1):
        values.append(memory * values[-1] + np.sqrt(1 - memory**2) * rng.normal())
    return np.array(values)


def room_noise(rng, length):
    white = rng.normal(size=length + 2000)
    hiss = lfilter([1], [1, -0.93], white)[2000:]
    hiss /= hiss.std()
    t = np.arange(length) / RATE
    hum = sum(a * np.sin(2 * np.pi * f * t + rng.uniform(0, 6.3)) for f, a in ((60, 0.6), (120, 0.35), (180, 0.15)))
    return 2.2e-4 * hiss + 0.8e-4 * rng.normal(size=length) + 1.2e-4 * hum


def room_response(rng):
    """A few early reflections and a short tail, 30 dB under the direct sound: a microphone near the mouth in a small treated room."""
    tail = rng.normal(size=int(0.18 * RATE)) * np.exp(-np.arange(int(0.18 * RATE)) / (0.03 * RATE))
    tail[: int(0.003 * RATE)] = 0
    tail *= 10 ** (-28 / 20) / np.sqrt((tail**2).sum())
    tail[0] = 1
    return tail


def cough(rng):
    def burst(seconds, attack, decay, bands):
        n = int(seconds * RATE)
        noise = rng.normal(size=n)
        shaped = sum(g * sosfilt(butter(2, [lo, hi], "bandpass", fs=RATE, output="sos"), noise) for lo, hi, g in bands)
        t = np.arange(n) / RATE
        return shaped * np.minimum(1, t / attack) * np.exp(-t / decay)

    first = burst(0.16, 0.003, 0.035, ((350, 900, 1.0), (1100, 2200, 1.0), (2600, 5500, 0.6)))
    second = burst(0.24, 0.03, 0.09, ((300, 800, 1.0), (1000, 1800, 0.5), (2500, 4500, 0.2)))
    out = np.zeros(int(0.42 * RATE))
    out[: len(first)] += first
    at = int(0.12 * RATE)
    out[at : at + len(second)] += 0.6 * second
    return out / np.abs(out).max()


def knock(rng):
    """Something bumps against the table."""
    t = np.arange(int(0.25 * RATE)) / RATE
    out = sum(
        a * np.sin(2 * np.pi * f * t + rng.uniform(0, 6.3)) * np.exp(-t / d)
        for f, a, d in ((95, 1.0, 0.05), (210, 0.8, 0.035), (640, 0.5, 0.015), (1500, 0.4, 0.008))
    )
    out += 0.5 * rng.normal(size=len(t)) * np.exp(-t / 0.004)
    return out / np.abs(out).max()


def breath(rng):
    """Breathing in before speaking."""
    n = int(rng.uniform(0.18, 0.35) * RATE)
    noise = sosfilt(butter(2, [700, 4500], "bandpass", fs=RATE, output="sos"), rng.normal(size=n))
    return noise / noise.std() * np.sin(np.pi * np.linspace(0, 1, n)) ** 1.5


def click(rng):
    """A mouse button, down and up."""
    out = np.zeros(int(0.12 * RATE))
    for at, gain in ((0, 1.0), (int(0.085 * RATE), 0.6)):
        n = int(0.006 * RATE)
        t = np.arange(n) / RATE
        out[at : at + n] += gain * (np.sin(2 * np.pi * 3100 * t) + rng.normal(size=n)) * np.exp(-t / 0.0012)
    return out / np.abs(out).max()


# ---------------------------------------------------------------- session


def plan_errors(rng, words, usual):
    """Trial (from 0) -> (kind, text to show, whether it should be excluded). At most one per trial, none in the first five."""
    kinds = [
        ("wrong", None, True),
        ("wrong", None, True),
        ("wrong", None, True),
        ("nothing", "No response", True),
        ("nothing", "No response", True),
        ("cough", "Cough over the vowel", True),
        ("knock", "A bump against the table during the vowel", True),
        ("early", "Started before the recording did: the beginning is missing", True),
        ("late", "Answered late: the end is cut off", True),
        ("clipped", "Too loud: the recording is clipped", True),
        ("quiet", "Very quiet, but usable", False),
        ("quiet", "Very quiet, but usable", False),
        ("creak", "Creaky voice at the end of the vowel; the first half is usable", False),
        ("creak", "Creaky voice at the end of the vowel; the first half is usable", False),
        ("creak", "Creaky voice at the end of the vowel; the first half is usable", False),
        ("corrected", None, True),
        ("filler", "Says “um” before the word; the vowel is clean", False),
        ("person", "Another person speaks before the word; the vowel is clean", False),
        ("click", "Mouse click before the word; the vowel is clean", False),
    ]
    if not usual:
        kinds = [kinds[i] for i in sorted(rng.integers(0, len(kinds), len(kinds)))]
    places = []
    while len(places) < len(kinds):
        place = int(rng.integers(5, TRIALS))
        if all(abs(place - other) > 2 for other in places) and not (kinds[len(places)][0] == "corrected" and words[place] == "dead"):
            places.append(place)
    errors = dict(zip(places, kinds))
    for trial, (kind, _, exclude) in list(errors.items()):
        if kind == "wrong":
            said = {"bed": "bad", "dead": "bed", "head": "dead", "bad": "bed", "bid": "bed"}[words[trial]]
            errors[trial] = (kind, f"Said “{said}” instead of “{words[trial]}”", exclude, said)
        elif kind == "corrected":
            errors[trial] = (kind, f"Said “dead” first, then “{words[trial]}”", exclude, words[trial])
        else:
            errors[trial] = (kind, errors[trial][1], exclude, words[trial])
    return errors


def session(folder, name, seed, compensation):
    rng = np.random.default_rng(seed)
    ort.set_seed(seed)  # before the voices are loaded: each takes its random numbers from here
    speaker = Voice(folder, name)
    other = Voice(folder, "norman" if speaker.gender == "female" else "kristin")
    ceilings = CEILINGS[speaker.gender]

    order = []
    while len(order) < TRIALS:
        block = [str(w) for w in rng.permutation(BLOCK)]
        if all(a != b for a, b in zip(order[-1:] + block, (order[-1:] + block)[1:])):
            order += block
    phases = [name for name, n in PHASES for _ in range(n * len(BLOCK))]
    ramp = PHASES[1][1] * len(BLOCK)
    shifts = np.array([{"baseline": 0, "washout": 0}.get(p, 1) for p in phases], float)
    first = PHASES[0][1] * len(BLOCK)
    shifts[first : first + ramp] = np.arange(1, ramp + 1) / ramp
    shifts *= SHIFT

    # Adaptation as a state that learns a part of what remains of the error and forgets a little.
    keep, learn = 0.97, 0.03 * compensation / (1 - compensation)
    state, adaptation = 0.0, []
    for shift in shifts:
        adaptation.append(state)
        state = keep * state - learn * (shift + state)
    adaptation = np.array(adaptation)
    print("adaptation at the end of hold: %.1f mel" % adaptation[phases.index("washout") - 1])

    errors = plan_errors(rng, order, seed == SEED)
    said = [errors[i][3] if i in errors else w for i, w in enumerate(order)]
    wanted = {w: round(1.2 * said.count(w)) + 2 for w in WORDS}  # some to spare
    takes = collect(speaker, rng, wanted)
    everyone = "ænd ðˈoʊz ɑːɹ ˈɑːn."
    parts = []
    while len(parts) != (2 if speaker.after == "." else 3):
        um = speaker.say("ˈʌm" + speaker.between + PHONEMES["bed"] + speaker.after, tempo=1.1)
        parts = pieces(um)
    um = um[slice(*parts[0])]
    aside = other.say("oʊkˈeɪ, " + everyone, tempo=0.95)

    # Drifts shared between pitch, level and tempo, and each trial's own part.
    effort, tempo = wander(rng, TRIALS, 0.95), wander(rng, TRIALS, 0.93)
    pitch = 2 ** ((0.5 * effort + 0.35 * wander(rng, TRIALS, 0.97) + rng.normal(0, 0.45, TRIALS)) / 12)
    level = 0.9 * effort + rng.normal(0, 1.1, TRIALS) - 1.0 * np.arange(TRIALS) / TRIALS
    speed = tempo + rng.normal(0, 0.9, TRIALS)
    # Without the part that looks like adaptation by chance, so that the adaptation has the stated size.
    shape = (adaptation - adaptation.mean()) / np.linalg.norm(adaptation - adaptation.mean())
    drift1 = wander(rng, TRIALS, 0.96)
    drift1 = 11 * (drift1 - drift1.mean() - shape * (shape @ drift1)) + rng.normal(0, 15, TRIALS)
    drift2 = 22 * wander(rng, TRIALS, 0.96) + rng.normal(0, 22, TRIALS)
    reaction = 0.36 + 0.03 * wander(rng, TRIALS, 0.95) + 0.09 * rng.gamma(2.0, 0.55, TRIALS)

    # Long takes go to slow moments.
    chosen, used = [None] * TRIALS, set()
    for word, found in takes.items():
        places = [i for i in range(TRIALS) if said[i] == word]
        found = sorted(found, key=lambda t: t["edges"][1] - t["edges"][0])
        for rank, place in enumerate(sorted(places, key=lambda i: speed[i])):
            chosen[place] = found[round(rank * (len(found) - 1) / max(1, len(places) - 1))]
    means = {w: np.median([formants(t) for t in found], axis=0) for w, found in takes.items()}
    print("natural formants:", {w: np.round(m) for w, m in means.items()})

    response = room_response(rng)
    at = 150 if seed == SEED else int(rng.integers(20, TRIALS - 30))
    lowered = range(at, at + 13)
    trials, truth, replaced, doubtful = [], [], 0, 0
    reserved = {id(t) for t in chosen}
    for i in range(TRIALS):
        kind, what, exclude, _ = errors.get(i, ("", "", False, ""))
        word, best = said[i], None
        for take in [chosen[i]] + [t for t in takes[word] if id(t) not in reserved and id(t) not in used]:
            own = formants(take)
            f1, f2 = means[word] + 0.8 * (own - means[word]) + (drift1[i], drift2[i])
            f1 = float(hertz(mel(f1) + adaptation[i]))
            sound, tracks, miss = render(take, f1, f2, pitch[i], kind == "creak", ceilings, rng)
            if best is None or miss < best[3]:
                best = sound, tracks, take, miss
            if miss < 1:
                break
        sound, tracks, take, miss = best
        used.add(id(take))
        replaced += take is not chosen[i]
        doubtful += miss >= 1
        start, end = take["edges"]
        sound *= 0.065 * 10 ** (level[i] / 20) / np.sqrt(np.mean(sound[start:end] ** 2))
        if kind == "quiet":
            sound *= 10 ** (-19 / 20)
        length = 32 * int(rng.integers(752, 772))
        begin = int(reaction[i] * RATE)
        begin = min(begin, length - len(sound) - 800)
        if kind in ("person", "filler", "corrected"):
            begin = max(begin, min(int(0.75 * RATE), length - len(sound) - 400))
        if kind == "early":
            begin = -(start + int(0.35 * (end - start)))
        if kind == "late":
            begin = length - start - int(0.55 * (end - start))

        clean = np.zeros(length + 4000)
        if kind != "nothing":
            a = max(0, begin)
            piece = sound[a - begin : a - begin + len(clean) - a]
            clean[a : a + len(piece)] += piece
            air = 0.0011 * rng.lognormal(0, 0.4) * breath(rng)
            at = begin - len(air) - int(rng.uniform(0.02, 0.08) * RATE)
            if rng.random() < 0.4 and at > 0 and kind not in ("person", "filler", "corrected"):
                clean[at : at + len(air)] += air
        onset, offset = max(0, begin + start), min(length - 1, begin + end)
        if kind == "cough":
            noise = cough(rng) * 0.32
            at = onset + (offset - onset) // 4
            clean[at : at + len(noise)] += noise
        if kind == "knock":
            noise = knock(rng) * 0.6
            at = onset + (offset - onset) // 3
            clean[at : at + len(noise)] += noise
        if kind == "click":
            noise = click(rng) * 0.09
            at = max(0, begin) - int(0.2 * RATE)
            clean[at : at + len(noise)] += noise
        if kind in ("person", "filler", "corrected"):
            if kind == "person":
                part = sosfilt(butter(2, 2800, fs=RATE, output="sos"), aside)[: int(0.6 * RATE)]
                size = 0.012
            else:
                part, size = um, 0.04
                if kind == "corrected":
                    spare = next(t for t in takes["dead"] if id(t) not in reserved and id(t) not in used)
                    used.add(id(spare))
                    part = spare["sound"]
            part = part * window(len(part), 0.02 * RATE, len(part) - 0.05 * RATE, 0.02 * RATE)
            at = max(0, begin - len(part) - int(0.05 * RATE))
            clean[at : at + len(part)] += part * size / np.sqrt(np.mean(part**2))
        if kind == "clipped":
            clean *= 2.6 / np.abs(clean).max()
        recorded = fftconvolve(clean, response)[:length] + room_noise(rng, length)
        recorded = np.clip(recorded * (10 ** (-9 / 20) if i in lowered else 1), -1, 32767 / 32768)
        trials.append(np.round(recorded * 32768).astype(np.int16))

        if i in lowered and not what:
            what = f"The recording level was lower from trial {lowered[0] + 1} to {lowered[-1] + 1}"
        entry = {"trial": i + 1, "what": what, "exclude": exclude}
        if kind != "nothing":
            heard = onset - begin, offset - begin
            entry |= {
                "word": word,
                "f1": round(middle(tracks[0], heard), 1),
                "f2": round(middle(tracks[1], heard), 1),
                "onset": round(onset / RATE, 4),
                "offset": round(offset / RATE, 4),
            }
        truth.append(entry)
    print(f"takes replaced: {replaced}; formants not found again within 40 and 90 Hz: {doubtful}")
    return order, phases, shifts, trials, truth, -adaptation[phases.index("washout") - 1]


# ---------------------------------------------------------------- files


def cells(texts):
    out = np.empty((1, len(texts)), object)
    out[0, :] = texts
    return out


def row(values):
    return np.array([values], float)


def indices(kinds, listed):
    return {k: row([i + 1 for i, x in enumerate(listed) if x == k]) for k in kinds}


def matlab(variables):
    out = io.BytesIO()
    savemat(out, variables, do_compression=True, oned_as="row")
    header = b"MATLAB 5.0 MAT-file, written by tools/trials-example of praatrs"
    return header.ljust(116) + out.getvalue()[116:]


README = """\
A simulated session of an altered-auditory-feedback experiment, for trying out the page Trials of praatrs (or any other tool):
https://joshuamandel.com/praatrs/trials.html

No person took part. The voice is a speech synthesiser. {trials} trials of about 1.5 s: single words shown on a screen and said aloud,
while F1 in the headphones is raised by up to {shift:.0f} mel.

{phases}

The simulated speaker lowers F1 against the shift, by {adapted:.0f} mel ({part:.0f} % of the shift) at the end of the hold phase.
Pitch, level, tempo and formants also vary from trial to trial and drift slowly. With all this, F1 is {measured:.0f} Hz lower
in the last 30 trials of the hold phase than in the baseline.

{participant}/expt.mat        words, vowels, conditions and shifts, as free-speech stores them (https://github.com/carrien/free-speech)
{participant}/data.mat        the microphone signal of each trial, as Audapter stores it (https://github.com/blab-lab/audapter_matlab),
                     but in 16-bit integers to save space. The signal in the headphones (signalOut) and Audapter's own tracks
                     (fmts, rms, ...) are not included. For MATLAB scripts that expect Audapter's scale:
                     for i = 1:numel(data), data(i).signalIn = double(data(i).signalIn) / 32768; end
{participant}/simulated.json  what is really in each trial, with the planted errors. Look at it after your own work.

In simulated.json, onset and offset are the edges of the vowel in seconds. The offset is where the energy above 1 kHz falls because the
tongue closes for the /d/; the murmur after it is not counted. f1 and f2 are the medians over the middle half, in Hz.

Sources: the Piper voices "ljspeech" (trained from scratch on the LJ Speech Dataset by Keith Ito, https://keithito.com/LJ-Speech-Dataset/)
and, for one remark in the background, "norman" (from scratch, on recordings from LibriVox.org), both by Bryce Beattie, both with their
recordings in the public domain (https://brycebeattie.com/files/tts/). Noises are computed.
Licence of this session: CC0 1.0, https://creativecommons.org/publicdomain/zero/1.0/
Made by tools/trials-example/generate.py of praatrs.
"""


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--voices", required=True)
    options.add_argument("--out", required=True)
    options.add_argument("--voice", default="ljspeech", choices=VOICES)
    options.add_argument("--seed", type=int, default=SEED)
    options.add_argument("--compensation", type=float, default=0.35, help="part of the shift that the speaker makes up for in the end")
    options = options.parse_args()

    order, phases, shifts, trials, truth, adapted = session(options.voices, options.voice, options.seed, options.compensation)
    words, vowels, conditions = list(WORDS), sorted(set(WORDS.values())), [p for p, _ in PHASES]
    listed = [WORDS[w] for w in order]
    expt = {
        "name": "example",
        "snum": PARTICIPANT,
        "gender": VOICES[options.voice][-1],
        "date": "26-Dec-2026",
        "conds": cells(conditions),
        "words": cells(words),
        "vowels": cells(vowels),
        "colors": cells(["white"]),
        "nblocks": TRIALS / len(BLOCK),
        "ntrials_per_block": float(len(BLOCK)),
        "ntrials": float(TRIALS),
        "breakFrequency": 2.0 * len(BLOCK),
        "breakTrials": row(range(2 * len(BLOCK), TRIALS, 2 * len(BLOCK))),
        "allConds": row([conditions.index(p) + 1 for p in phases]),
        "allWords": row([words.index(w) + 1 for w in order]),
        "allVowels": row([vowels.index(v) + 1 for v in listed]),
        "allColors": row([1] * TRIALS),
        "listConds": cells(phases),
        "listWords": cells(order),
        "listVowels": cells(listed),
        "listColors": cells(["white"] * TRIALS),
        "shiftMags": np.round(row(shifts), 4),
        "shiftAngles": row([0] * TRIALS),
        "timing": {"stimdur": 1.5, "visualfbdur": 0.5, "interstimdur": 0.5, "interstimjitter": 0.5},
        "inds": {"conds": indices(conditions, phases), "words": indices(words, order), "vowels": indices(vowels, listed)},
    }
    data = np.empty((1, TRIALS), [("signalIn", object), ("params", object)])
    for i, signal in enumerate(trials):
        data[0, i] = (signal[:, None], {"sr": float(RATE), "fs": float(RATE)})

    text = (
        "Generated: a speech synthesiser says every word, with drifts, an adaptation to the F1 shift, "
        "room noise and errors added on purpose."
    )
    entries = ",\n".join(json.dumps(t, ensure_ascii=False) for t in truth)
    lines, first = [], 1
    for (name, blocks), about in zip(PHASES, ("no shift", "the shift grows by equal steps", "full shift", "no shift")):
        last = first + blocks * len(BLOCK) - 1
        lines.append(f"  {name.capitalize():9} trials {first:3} to {last:3}   {about}")
        first = last + 1
    usual = {w: np.mean([t["f1"] for t, p in zip(truth, phases) if p == "baseline" and t.get("word") == w]) for w in WORDS}
    end = phases.index("washout")
    measured = -np.mean([t["f1"] - usual[t["word"]] for t in truth[end - 30 : end] if "f1" in t])
    readme = README.format(
        trials=TRIALS,
        shift=SHIFT,
        adapted=adapted,
        part=100 * adapted / SHIFT,
        measured=measured,
        participant=PARTICIPANT,
        phases="\n".join(lines),
    )
    files = {
        "README.txt": readme.encode(),
        f"{PARTICIPANT}/expt.mat": matlab({"expt": expt}),
        f"{PARTICIPANT}/data.mat": matlab({"data": data}),
        f"{PARTICIPANT}/simulated.json": f'{{"simulated": {json.dumps(text)}, "trials": [\n{entries}\n]}}\n'.encode(),
    }
    with zipfile.ZipFile(options.out, "w") as archive:
        for name, content in files.items():
            info = zipfile.ZipInfo(name, (2026, 12, 26, 12, 0, 0))
            info.compress_type = zipfile.ZIP_STORED if name.endswith(".mat") else zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            archive.writestr(info, content)
            print(f"{name}: {len(content) / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
