"""Real MFA, each file by itself with one pass: what `mfa align_one` does, for many files in one process.
usage: align_alone.py MODELDIR DICT ITEMS.json SETS SET OUT.csv [--dither X] [--beam B] [--retry-beam B] [--fine-tune]
The dictionary is loaded once; for each file the steps are those of align_one.py (own mean, final.alimdl, no fMLLR)."""
import argparse, csv, json, time
from pathlib import Path

a = argparse.ArgumentParser()
for x in ("model", "dict", "items", "sets", "set", "out"):
    a.add_argument(x)
a.add_argument("--dither", type=float)
a.add_argument("--beam", type=int, default=10)
a.add_argument("--retry-beam", type=int, default=40)
a.add_argument("--fine-tune", action="store_true")
a = a.parse_args()

import soundfile as sf
from kalpy.aligner import KalpyAligner
from kalpy.exceptions import AlignerError
from kalpy.fstext.lexicon import LexiconCompiler
from kalpy.utterance import Segment, Utterance
from montreal_forced_aligner.dictionary.mixins import (DEFAULT_BRACKETS, DEFAULT_CLITIC_MARKERS, DEFAULT_COMPOUND_MARKERS, DEFAULT_PUNCTUATION,
                                                       DEFAULT_WORD_BREAK_MARKERS)
from montreal_forced_aligner.models import AcousticModel
from montreal_forced_aligner.online.alignment import tokenize_utterance_text
from montreal_forced_aligner.tokenization.simple import SimpleTokenizer

model = AcousticModel(Path(a.model))
if a.dither is not None:
    model.meta["features"]["dither"] = a.dither
p = model.parameters
lex = LexiconCompiler(disambiguation=False, silence_probability=p["silence_probability"], initial_silence_probability=p["initial_silence_probability"],
                      final_silence_correction=p["final_silence_correction"], final_non_silence_correction=p["final_non_silence_correction"],
                      silence_phone=p["optional_silence_phone"], oov_phone=p["oov_phone"], position_dependent_phones=p["position_dependent_phones"],
                      phones=p["non_silence_phones"], ignore_case=True)
lex.load_pronunciations(a.dict)
lex.create_fsts()
tok = SimpleTokenizer(word_table=lex.word_table, word_break_markers=DEFAULT_WORD_BREAK_MARKERS, punctuation=DEFAULT_PUNCTUATION,
                      clitic_markers=DEFAULT_CLITIC_MARKERS, compound_markers=DEFAULT_COMPOUND_MARKERS, brackets=DEFAULT_BRACKETS, ignore_case=True)
al = KalpyAligner(model, lex, beam=a.beam, retry_beam=a.retry_beam)
items = json.loads(Path(a.items).read_text())[a.set]
t0, failed = time.time(), []
with open(a.out, "w", newline="", encoding="utf8") as f:
    w = csv.writer(f)
    w.writerow(["file", "speaker", "tier", "label", "start", "end"])
    for n, i in enumerate(items):
        wav = Path(a.sets) / i["file"]
        utt = Utterance(Segment(wav, 0.0, sf.info(wav).duration, 0), tokenize_utterance_text(i["text"], lex, tok, None))
        try:
            ctm = al.fine_tune_alignments(utt) if a.fine_tune else al.align_utterance(utt)
        except AlignerError:
            failed.append(i["key"])
            continue
        tokens = iter(utt.transcript.split())  # an unknown word is <unk> in the result: write what was said, as `mfa align` does
        for x in ctm.word_intervals:
            label = x.label if x.label == "<eps>" else next(tokens)
            w.writerow([i["key"], i["speaker"], "words", label, f"{x.begin:.4f}", f"{x.end:.4f}"])
            for q in x.phones:
                w.writerow([i["key"], i["speaker"], "phones", q.label, f"{q.begin:.4f}", f"{q.end:.4f}"])
        if n % 200 == 199:
            print(n + 1, round(time.time() - t0), "s", flush=True)
print(a.set, len(items), "files,", round(time.time() - t0), "s without loading; failed:", failed)
