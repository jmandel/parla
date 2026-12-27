# Speech models: what is known, 27 December 2026

**State: unfinished. No recogniser has been measured yet, in a browser or outside one, so there is no recommendation and no prototype.**
The session that wrote this was refused permission to run the recognisers. Done: which candidates exist, what their licences allow, their sizes, the
test recordings, and Praat's own aligner against boundaries set by people.

## Recognisers

Sizes are of the files we downloaded, in MB (millions of bytes), the runtime gzipped. **The word error rates are the publishers' or, where marked †,
a competitor's; none is ours.** They come from different test sets and cannot be compared between rows, except the † ones with each other
(average of seven public sets).

| Model | Weights | Runtime | Licence of the weights | Published word error rate |
|---|---:|---:|---|---|
| TinyASR, English-Russian-Ukrainian | 33.4 + 1.9 (speech detector) | 0.3, Rust | GPL-3.0-or-later, code and weights | 7.8% on FLEURS |
| Cactus Whistle, 7 languages | 16.9 | 0.5, no source found | Apache-2.0 | 16.0% † |
| Moonshine tiny | 28.2 | 3.8 (ONNX Runtime Web) | MIT | 15.9% † |
| Moonshine base | 63.0 | 3.8 | MIT | 12.0% † |
| Whisper tiny.en, 8 bits | 40.8 | 3.8 | MIT | 15.9% † |
| Whisper base.en, 8 bits | 76.9 | 3.8 | MIT | 12.6% † |
| NeMo Conformer CTC small, 8 bits | 46.4 (19.0 gzipped) | 3.8 | CC BY 4.0 by NVIDIA; the ONNX copy says Apache-2.0 | not looked up |
| Zipformer small, LibriSpeech only | 27.6 | 3.8 | Apache-2.0 | not looked up |
| sanoASR 5M, LibriSpeech only | 6.7 | 0.1 | Apache-2.0; its notes leave the runtime's terms open | 5.0% on LibriSpeech dev-clean; its authors warn of much worse outside audiobooks |

† Table on the page of Phonon Nano, measured by its makers, with other weight formats than those listed here.

Left out for their licence: **Phonon Nano** (8.4 MB, 14.6% †): larger organisations need a paid licence and a notice must be shown, which GPL-3 does not
allow to be added. **VoxNexus 24M** (31 MB, 8.2% †): needs an account to download; its licence was not readable and is reported to be non-commercial.
**Kroko**: 156 MB, above the limit of 100 MB per file.

Measure **TinyASR first**. That is a choice of order, not a result: its licence is Parla's own, it is Rust without dependencies and builds to
WebAssembly for one thread (built here, 0.88 MB, not run), it gives word times, and it has packs for 75 languages. From its source: its beam search
holds several scored readings but returns only the best, and its time steps are 40 ms, so its word times are coarse.

## Boundaries: Praat's aligner

Praat 7.0.04, *Align interval*, "English (America)", with the correct text. Ranges are 95%, from resampling speakers.

| Boundary | Number | Median error | Within 20 ms | Within 50 ms |
|---|---:|---:|---:|---:|
| Start of a word inside a sentence (TIMIT sample, 16 speakers) | 1068 | 26.5 ms (23.1 to 29.1) | 41% (37 to 45) | 73% (70 to 77) |
| Start of the vowel in *had, heed, ...* (Hillenbrand, 139 speakers) | 1668 | 25.1 ms (22.9 to 27.7) | 42% (38 to 45) | 79% (75 to 82) |
| End of that vowel | 1668 | 34.8 ms (31.8 to 38.2) | 30% (26 to 33) | 65% (61 to 68) |

- 18 of the 160 sentences are left out, because Praat and the corpus divide the words differently (such as contractions).
- In all 160 sentences Praat's first word starts at 0 and its last ends with the file, silence included, though the option to trim silences was on. Those edges are
  not in the table. For single words this matters: the word's outer edges have to come from elsewhere.
- Vowels start 15 ms early and end 28 ms late in the median, so their durations are too long.
- TIMIT's phones were checked by people; its word times were derived from those phones by a program.

No other aligner has been measured, so whether a small model does better is open. Candidates seen, none tried: `Peacockery/hubert-base-phoneme-en`
(Apache-2.0, 95 million weights, about 95 MB at 8 bits) and wav2vec2 models with eSpeak's phones, which are larger.

## Test recordings

`parity/speech/get_testsets.py` fetches them; nothing is kept in git.

| Set | Contents | Terms | Limits |
|---|---|---|---|
| `timit` | 160 sentences, 16 speakers, words and phones with times | CC BY-NC-SA, as distributed with NLTK | may be in some training sets |
| `ked` | 450 sentences, one speaker, phones set by hand | research and evaluation only | not yet used |
| `hvd` | 1668 single words, 139 men, women and children, vowel edges set by people | hosted with the author's permission; no licence for the recordings stated | 12 words |
| `pvqd_whole` | the 40 least periodic voices of a voice clinic | CC BY 4.0 | the clinicians' ratings could not be downloaded; chosen by CPPS instead. Not yet cut into sentences |
| `edacc` | conversation, many accents | reported CC BY-SA; check | not yet checked |
| `commands` | Speech Commands, 35 words, 12 each | CC BY 4.0 | probably in some training sets |
| `babble` | `timit` in babble at 5 dB | as `timit` | made, not recorded |

The first three are complete. The others were still being fetched when this was written.

## Not answered

Accuracy, time and memory of every recogniser; WebGPU; several readings and ranking them by alignment; any model's boundaries; a synthetic voice as reference;
detecting a wrong word in a trial, on public recordings or on the simulated session. The prototype and where to host the weights depend on these.

## To go on

`get_testsets.py WORKDIR`, `get_models.sh WORKDIR`, then, under the timing lock, `bun parity/speech/browser/run.ts WORKDIR speed tinyasr`, and
`... texts CANDIDATE` for what each hears. **`browser/` has never been run**, nor has `get_models.sh` in its present form. For an aligner:
`align.praat`, then `score_boundaries.py WORKDIR NAME`; these two made the table above.
