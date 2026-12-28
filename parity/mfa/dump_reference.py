"""Run the real MFA (Kalpy) step by step as `mfa align_one` does, and write every intermediate value.

usage: dump_reference.py MODELDIR DICT OUTDIR WAV... [--dither X] [--second-pass]     (the text is in NAME.txt beside NAME.wav; writes OUTDIR/NAME/)
One WAV per process for align_one: Kaldi's dither draws from C rand(), which starts equal in each process, so a run repeats exactly.
Several WAV are taken as one speaker: common mean and common fMLLR transform, as `mfa align` does with a speaker's folder.
The steps are those of montreal_forced_aligner/command_line/align_one.py and kalpy/aligner.py (MFA 3.4.5, Kalpy 0.10.6).
--second-pass adds what `mfa align` does after that: fMLLR and a second alignment with final.mdl.
"""
import argparse, json
from pathlib import Path

import numpy as np

a = argparse.ArgumentParser()
for x in ("model", "dict", "out"):
    a.add_argument(x)
a.add_argument("wav", nargs="+")
a.add_argument("--dither", type=float)
a.add_argument("--second-pass", action="store_true")
a = a.parse_args()

from _kalpy import transform
from _kalpy.feat import splice_frames
from _kalpy.transform import apply_transform
from _kalpy.util import ConstIntegerSet
from kalpy.aligner import KalpyAligner
from kalpy.feat.cmvn import CmvnComputer
from kalpy.fstext.lexicon import LexiconCompiler
from kalpy.fstext.utils import kaldi_to_pynini
from kalpy.utterance import Segment
from kalpy.utterance import Utterance
from montreal_forced_aligner.dictionary.mixins import (DEFAULT_BRACKETS, DEFAULT_CLITIC_MARKERS, DEFAULT_COMPOUND_MARKERS, DEFAULT_PUNCTUATION,
                                                       DEFAULT_WORD_BREAK_MARKERS)
from montreal_forced_aligner.models import AcousticModel
from montreal_forced_aligner.online.alignment import tokenize_utterance_text
from montreal_forced_aligner.tokenization.simple import SimpleTokenizer
import soundfile as sf

save = lambda folder, name, m: np.save(folder / name, np.asarray(m.numpy() if hasattr(m, "numpy") else m))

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


class Item:
    """One recording: its folder, its text and its features as far as they are known."""
    def __init__(self, wav):
        self.wav, self.out = wav, Path(a.out) / Path(wav).stem
        self.out.mkdir(parents=True, exist_ok=True)
        self.raw = Path(wav).with_suffix(".txt").read_text(encoding="utf8")
        self.duration = sf.info(wav).duration
        self.text = tokenize_utterance_text(self.raw, lex, tok, None)
        self.utt = Utterance(Segment(Path(wav), 0.0, self.duration, 0), self.text)
        self.utt.generate_mfccs(model.mfcc_computer)
        save(self.out, "mfcc", self.utt.mfccs)


def write_graph(path, graph):  # state, next state, transition-id, word-id, cost; final states with their cost
    g = kaldi_to_pynini(graph)
    with open(path, "w") as f:
        print("start", g.start(), file=f)
        for s in g.states():
            for arc in g.arcs(s):
                print(s, arc.nextstate, arc.ilabel, arc.olabel, float(arc.weight), sep="\t", file=f)
            if float(g.final(s)) != float("inf"):
                print(s, float(g.final(s)), sep="\t", file=f)


def describe(ali, aligner, it):
    tm = aligner.transition_model
    ctm = ali.generate_ctm(tm, lex.phone_table, model.mfcc_computer.frame_shift)
    h = lex.phones_to_pronunciations(ali.words, ctm, transcription=False, text=it.text)
    h.update_utterance_boundaries(0.0, it.duration)
    ids = list(ali.alignment)
    return dict(likelihood=ali.likelihood, frames=len(ids), transition_ids=ids, pdf_ids=[tm.TransitionIdToPdf(i) for i in ids],
                phone_ids=[tm.TransitionIdToPhone(i) for i in ids], hmm_states=[tm.TransitionIdToHmmState(i) for i in ids],
                self_loops=[bool(tm.IsSelfLoop(i)) for i in ids], word_ids=list(ali.words),
                frame_loglikes=[float(x) for x in ali.per_frame_likelihoods.numpy()],
                words=[dict(label=w.label, begin=round(w.begin, 6), end=round(w.end, 6), phones=[[q.label, round(q.begin, 6), round(q.end, 6)] for q in w.phones])
                       for w in h.word_intervals])


items = [Item(w) for w in a.wav]
cmvn = CmvnComputer().compute_cmvn_from_features([i.utt.mfccs for i in items])
al = KalpyAligner(model, lex)
first = al.ali_aligner or al.aligner
for i in items:
    save(i.out, "cmvn_stats", cmvn)
    i.utt.apply_cmvn(cmvn)
    save(i.out, "mfcc_cmn", i.utt.mfccs)
    save(i.out, "spliced", splice_frames(i.utt.mfccs, 3, 3))
    i.feats = i.utt.generate_features(model)
    save(i.out, "feats", i.feats)
    graph = al.graph_compiler.compile_fst(i.text)
    write_graph(i.out / "graph.txt", graph)
    i.ali = first.align_utterance(graph, i.feats)
    i.info = dict(wav=i.wav, text=i.raw, normalized_text=i.text, duration=i.duration, mfcc_options=dict(model.mfcc_computer.parameters),
                  align_options=dict(beam=first.beam, retry_beam=first.retry_beam, acoustic_scale=first.acoustic_scale, transition_scale=first.transition_scale,
                                     self_loop_scale=first.self_loop_scale, boost_silence=al.boost_silence, careful=first.careful),
                  model_of_pass_1=Path(first.acoustic_model_path).name, pass_1=describe(i.ali, first, i))
    found, words = {}, set(i.text.split())
    for l in open(a.dict, encoding="utf8"):
        f = l.split()
        if f and f[0].lower() in words:
            found.setdefault(f[0].lower(), []).append(l.rstrip("\n"))
    i.info["dictionary_lines"] = found
    i.info["words_missing_from_dictionary"] = [w for w in i.text.split() if not lex.word_table.member(w)]

if a.second_pass:
    am1, tm1, am2, tm2 = first.acoustic_model, first.transition_model, al.aligner.acoustic_model, al.aligner.transition_model
    acc = transform.FmllrDiagGmmAccs(am2.Dim())
    for i in items:
        acc.accumulate_from_alignment(tm1, am1, tm2, am2, i.feats, list(i.ali.alignment), ConstIntegerSet(lex.silence_symbols), 0.0, rand_prune=0.0, distributed=False,
                                      two_models=True)
    o = transform.FmllrOptions()
    o.update_type, o.min_count, o.num_iters = "full", 500.0, 40
    trans, impr, count = acc.compute_transform(am2, o)
    identity = bool(np.array_equal(trans.numpy(), np.eye(am2.Dim(), am2.Dim() + 1, dtype=np.float32)))
    for i in items:
        save(i.out, "fmllr", trans)
        feats2 = apply_transform(i.feats, trans)
        save(i.out, "feats_fmllr", feats2)
        ali2 = al.aligner.align_utterance(al.graph_compiler.compile_fst(i.text), feats2)
        i.info["fmllr"] = dict(frames_counted=count, improvement=impr, min_count=500.0, identity=identity)
        i.info["pass_2"] = describe(ali2, al.aligner, i)
for i in items:
    (i.out / "alignment.json").write_text(json.dumps(i.info, indent=1, ensure_ascii=False), encoding="utf8")
    print(i.out.name, i.info["pass_1"]["frames"], "frames |", " ".join(f"{x['label']}:{x['begin']:g}" for x in i.info["pass_1"]["words"]))
