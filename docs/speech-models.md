# Speech models: measurements, 27 December 2026

Parla finds the words of a recording with **TinyASR** (English, 35.6 MB, loaded at the first use). It was chosen from nine recognisers by the
measurements below. How the words are used: [WORDS.md](WORDS.md).

## Recognisers

Word errors: words left out, added or replaced, per word said, without regard to capitals and punctuation. In brackets the 95% range, from
resampling speakers. All ran in Chromium with the files a page would load, one thread, without cross-origin isolation, except the row "in Parla", which is
the same program compiled for this machine.

| | Sentences, 16 speakers | Sentences, 1 speaker | In babble, 5 dB | Conversation, accents | Voice clinic | Single words right |
|---|---:|---:|---:|---:|---:|---:|
| **TinyASR in Parla** | 8.2% (6.1–10.6) | 6.4% (5.4–7.5) | 24.5% (20.4–29.1) | 30.4% (27.1–34.0) | 19.0% (11.3–26.9) | 75% |
| TinyASR as published | 8.0% (6.0–10.4) | 6.7% (5.7–7.7) | 25.2% (20.6–30.7) | 29.6% (26.3–33.3) | 19.8% (13.1–27.2) | 42% |
| Moonshine base | 7.7% (5.4–10.1) | 6.4% (5.2–7.4) | 36.3% (31.1–43.0) | 33.3% (30.1–36.8) | 52.1% (37.7–67.5) | 61% |
| Moonshine tiny | 9.4% (6.2–13.4) | 11.6% (10.0–13.3) | 54.3% (45.3–63.9) | 42.2% (37.2–48.1) | 45.1% (34.7–56.8) | 51% |
| Cactus Whistle | 10.8% (7.8–14.2) | 13.5% (11.9–15.2) | 46.9% (41.0–53.6) | 36.2% (32.9–39.9) | 25.3% (19.3–32.5) | 55% |
| Whisper base.en, 8 bits | 6.5% (4.0–9.2) | | | | | |
| Whisper tiny.en, 8 bits | 9.3% (5.9–13.0) | 11.4% (9.7–13.0) | | | | |
| Conformer CTC small | 8.5% (6.4–11.0) | 9.6% (8.3–10.8) | | | | |
| Zipformer small | 8.9% (6.5–11.8) | 12.8% (11.3–14.3) | | | | |
| sanoASR 5M | 13.9% (10.9–18.0) | | | | | |

Empty: not run. Whisper base.en was as good as any on clean sentences, but takes 4 s for 10 s of sound and more than twice the download. Only TinyASR got the
0.6 s of silence described below; it might help the others with single words too.

What these numbers cannot show:

- **Training sets are not published in full.** The sentences (TIMIT) and the single words (Speech Commands) are old, widespread corpora and may be in any of
  them. For the voice clinic and the accents we do not know either.
- **The clinic's recordings are whole files:** two held vowels, then six fixed sentences. A recogniser that writes words during the vowels is charged for
  them, which may hurt Moonshine most. The 40 are those with the lowest CPPS of 296, not those that clinicians rated worst. We assume that everybody read the
  sentences as printed.
- The babble is made from the same sentences. The conversations are 131 turns without overlap, by 48 speakers with 24 accents.
- The changes to TinyASR were chosen on these same recordings, so the row "in Parla" is slightly favoured, most of all for single words.

### Size, time and memory

| | Download with program, MB | Licence of the weights | Files loaded | 3 s | 10 s | 30 s | Most memory, MB |
|---|---:|---|---:|---:|---:|---:|---:|
| TinyASR as published | 35.6 | GPL-3.0-or-later | 0.3 s | 0.6 s | 1.3 s | 3.1 s | 290 |
| Whistle | 17.4 | Apache-2.0; no source of its program found | 0.1 s | 0.4 s | 1.3 s | 4.8 s | 230 |
| Moonshine tiny * | 32 | MIT | 2.1 s | 0.2 s | 0.7 s | 3.0 s | 700 |
| Moonshine base * | 67 | MIT | 3.0 s | 0.5 s | 1.9 s | 6.5 s | 750 |
| Whisper tiny.en * | 45 | MIT | 2.3 s | 1.6 s | 2.3 s | 3.4 s | 620 |
| Whisper base.en * | 81 | MIT | 2.2 s | 3.5 s | 4.0 s | 6.9 s | 780 |
| Conformer CTC small * | 50 | CC BY 4.0 | 2.0 s | 0.2 s | 0.5 s | 2.2 s | 490 |
| Zipformer small * | 31 | Apache-2.0 | 2.1 s | 0.3 s | 0.8 s | 2.2 s | 500 |
| sanoASR 5M * | 6.8 | Apache-2.0; terms of the program open | 0.1 s | 0.2 s | 0.7 s | 3.4 s | 220 |

Ryzen 3600, one repeated sentence. Rows with * were timed while other work ran on the machine: they may be too slow, so small differences to the others mean
nothing. The memory is that of the page's process, of which an empty page has 125. WebGPU was not tried.

Not considered because of the licence: Phonon Nano (8 MB; large organisations need a paid licence, and a notice must be shown). VoxNexus (31 MB) needs an
account. Kroko has 156 MB in one file.

## What Parla changes in TinyASR

- **0.6 s of silence on both sides.** Its speech detector needs time before and after a word: without the silence, 54% of the recordings of single words gave
  nothing, with it 19%. The sentences do not change measurably.
- **It does not ask at every pause whether the speaker has finished.** That heard everything again each time and was also what put "..." after single words. 10 s take
  1.25 s instead of 3.0 s. Word errors change by less than their range.
- **Doubtful words are marked** (`sure: false`), by the probability of the piece of the word that it was least certain of, below 0.8. In a pair of a right and a wrong word
  the wrong one has the lower probability in 81% (sentences) to 85% (conversation) of cases. A fifth (sentences) to a half (conversation) of the marked words are wrong; a
  little more than half of the wrong ones are marked. So a word without a mark can be wrong too.

In the app (`engine.transcribe`), files already loaded: 10 s of speech in 1.25 s, 30 s in 3.8 s, 2 minutes in 15.4 s. Not measured on a phone.

Its times of words have steps of 40 ms. They serve to divide the text at pauses; the boundaries come from the aligner.

## Several readings

The recogniser's five best readings of a sentence, ranked by how well Praat's aligner can warp them onto the recording, or by both measures together:

| Word errors | Its own first | Best alignment | Both | If the best of the five were known |
|---|---:|---:|---:|---:|
| Sentences | 7.8% | 12.3% | 7.8% | 3.3% |
| Conversation, accents | 29.1% | 31.8% | 29.1% | 26.2% |
| In babble | 22.9% | 29.5% | 22.9% | 17.0% |

**Alignment does not choose better, so it is left out.** The weight of the two measures was chosen on other speakers than those it was tested on, and always came out as
zero. The experiment is in commit b6a4506. The last column shows that a person could gain from seeing the other readings.

## Which word of a short list

Here the recogniser does not write freely: it gives the probability of each word of the list for the recording.

| | Right word named |
|---|---:|
| Speech Commands, 420 recordings, all 35 words as the list | 97.9% (96.2–99.3) |
| The same, lists of nine of these words at random | 99.2% on average |
| Hillenbrand's *h_d*, 1668 recordings, all 12 words as the list | 47.4% (46.2–48.6) |
| Simulated session, 209 ordinary trials, its five words (bed, bid, bad, head, dead) | 79% |

**Good for words that differ in more than the vowel, poor for words that differ only in it**, which is what experiments on vowels use. *hid* was taken for *head* in 85% of
cases, *who'd* always for *hood*, *hawed* and *hoed* nearly always for *hod*. Correcting for how often it prefers each word helps some words and harms others (54.8%).

"Another word than expected was said", for the *h_d* words: a limit that wrongly points out 5% of the right trials finds 72% of the wrong ones. On Speech Commands it finds all.
The simulated session has three trials with a wrong word; among its 240 trials, ordered by doubt, they are at places 7, 9 and 10. So the measure can order trials for a
person to listen to. It cannot decide. That voice is a synthesiser, so this says little about people. The nine words *bed bid bad head hid had dead did dad* were not
tested on people: we know of no public recordings of all of them. For vowels, comparing formants with the speaker's other trials may be the better way; not measured.

This scoring is not in the app; it is in `third_party/tinyasr/src/given.rs`, about 40 ms for each word of the list on this machine.

## Boundaries: Praat's aligner

Praat 7.0.04, *Align interval*, "English (America)", with the correct text. Ranges are 95%, from resampling speakers.

| Boundary | Number | Median error | Within 20 ms | Within 50 ms |
|---|---:|---:|---:|---:|
| Start of a word inside a sentence (TIMIT sample, 16 speakers) | 1068 | 26.5 ms (23.1–29.1) | 41% (37–45) | 73% (70–77) |
| Start of the vowel in *had, heed, ...* (Hillenbrand, 139 speakers) | 1668 | 25.1 ms (22.9–27.7) | 42% (38–45) | 79% (75–82) |
| End of that vowel | 1668 | 34.8 ms (31.8–38.2) | 30% (26–33) | 65% (61–68) |

18 of the 160 sentences are left out, because Praat and the corpus divide the words differently. Vowels start 15 ms early and end 28 ms late in the median. The first word
starts with the recording and the last ends with it, silence included. TIMIT's phones were checked by people; its word times were derived from those by a program.

## Boundaries: MFA's method

Parla has the alignment of the Montreal Forced Aligner in Rust ([WORDS.md](WORDS.md#the-method-of-the-montreal-forced-aligner)). Three questions: does it give what MFA gives, what does
the small download cost, and is it better than Praat's method?

### Against MFA itself

MFA 3.4.5, `mfa align_one` or the same steps for many files, model and dictionary `english_us_arpa` 3.0.0, all numbers with 32 bits. Compared are the names of all phones and their starts, which are multiples of 10 ms.
"hayed", which the dictionary lacks, was added for Hillenbrand's words.

| | Recordings | The same in every phone | Phones with the same start, in recordings with the same phones |
|---|---:|---:|---:|
| 15 recordings, without noise (`dither` 0) | 15 | 15 | 396 of 396 |
| The same, with MFA's noise | 15 | 15 | 396 of 396 |
| TIMIT sample | 160 | 159 | 5,578 of 5,578 |
| Hillenbrand's words | 1,668 | 1,668 | 8,072 of 8,072 |
| ked | 99 | 99 | 3,245 of 3,245 |
| TIMIT in babble | 160 | 153 | 5,451 of 5,457 |
| TIMIT in babble, both with a beam of 100, then 400 | 160 | 160 | 5,665 of 5,665 |

There is one cause of difference: the width of the search. Both follow only paths that are at most 10 units worse than the best one so far, but the costs of a word are added at slightly different
moments, so that MFA sometimes loses a path that Parla keeps, or the other way round. With a wide search all are the same. In the TIMIT sentence that differs, MFA loses the better path and starts "causes" and "him" 0.18 s
before the people's times, Parla 0.01 to 0.02 s from them. In the app the search is wide from the start.

The noise is no source of difference, since Parla has the same random numbers. How much chance is in it: without noise, 6 of the 396 starts move, each by 10 ms. One recording of ked is not in the table: its text contains
a remark, MFA finds no alignment, and Parla reads the remark's signs differently.

### What the noise is for

160 TIMIT sentences with 0.7 s of digital silence before and after:

| | Not aligned with MFA's search | Starts of words within 20 ms, in the app | Over 100 ms off |
|---|---:|---:|---:|
| With MFA's noise | 0 | 73.5% | 1.2% |
| Without noise | 32 | 61.2% | 10.6% |

Without digital silence it makes no difference: 72.8% and 72.9% within 20 ms.

### What the small download costs

The published files for one pass have 57 MB. Parla rounds means and variances of the 150,000 Gaussians to steps, one byte each, and compresses. Coarser steps compress better:

| Step of means; of variances | Model, MB | Phones with the same start as with 32 bits (TIMIT) | Words within 20 ms: TIMIT, babble | Phones within 20 ms: TIMIT, babble | End of the vowel within 20 ms |
|---|---:|---:|---:|---:|---:|
| none, 32 bits | 48 | 100% | 73.4%, 56.3% | 88.2%, 70.7% | 85.8% |
| 0.05 standard deviations; 5% | 9.1 | 99.0% | 73.6%, 55.9% | 88.2%, 70.2% | 85.9% |
| **0.25; 20%** | **6.1** | **96.1%** | **73.5%, 56.2%** | **88.0%, 70.3%** | **86.0%** |
| 0.5; 40% | 4.5 | 92.2% | 73.5%, 56.7% | 88.2%, 70.1% | 86.0% |
| 1; 60% | 3.3 | 86.6% | 74.3%, 55.6% | 87.9%, 68.9% | 86.7% |

Even the coarsest is hardly worse against people's boundaries. Chosen is a middle one that also stays close to MFA: 99.6% of the starts are within 10 ms of those with 32 bits. Its only loss
beyond chance is in babble: phones within 50 ms 87.7% instead of 88.3% (difference -0.6, -1.0 to -0.1).

Two other ways to save bring nothing. **A second pass** with adaptation to the speaker would double the download; on single recordings it is no better on clean speech and worse in babble, and for 30 s of one speaker, where it really adapts, it had 68.4%
of the starts of words within 20 ms against 68.3%. (That program is in commit 38bff10.) **Leaving out rare pronunciations** saves at most 0.06 of 1.4 MB, since only 8,791 of the 208,651 are second ones. All are kept.

### Against people, beside Praat's method

The app's version, scored by `parity/mfa/score.py` on the same boundaries for all; ranges are 95%, from resampling speakers (ked: sentences).

| | | Median error, ms | Within 20 ms | Within 50 ms | Over 100 ms |
|---|---|---:|---:|---:|---:|
| Start of a word (TIMIT, 1211) | Praat's method | 26.1 (23.0–28.6) | 41.2% (38–45) | 73.5% | 11.6% |
| | MFA | 10.0 (8.9–11.2) | 72.7% (69–76) | 93.1% | 1.7% |
| | **MFA's method in the app** | 10.0 (8.9–10.6) | 73.5% (70–77) | 93.4% | 1.3% |
| Phones (TIMIT, 4039) | Praat's method | 21.9 (20.1–23.7) | 46.7% (44–50) | 78.9% | 9.6% |
| | MFA | 7.4 (6.9–7.5) | 89.1% (88–90) | 99.1% | 0.2% |
| | **in the app** | 7.5 (6.9–7.5) | 89.2% (88–90) | 99.2% | 0.1% |
| Phones (ked, 2578) | Praat's method | 19.4 (17.9–21.3) | 50.7% (48–54) | 82.8% | 6.4% |
| | MFA | 6.8 (6.4–7.3) | 89.8% (89–91) | 99.3% | 0.0% |
| | **in the app** | 6.7 (6.3–7.2) | 89.7% (89–91) | 99.3% | 0.0% |
| Start of a word (babble, 1211) | Praat's method | 38.0 (34.4–41.8) | 29.9% (27–34) | 60.4% | 19.3% |
| | MFA | 16.4 (13.6–19.4) | 55.7% (51–60) | 75.8% | 10.2% |
| | **in the app** | 15.4 (13.1–18.3) | 56.2% (52–61) | 76.2% | 9.2% |
| Start of the vowel (Hillenbrand, 1668) | Praat's method | 25.1 (22.8–27.6) | 41.6% (38–46) | 78.5% | 1.1% |
| | MFA | 6.0 (5.0–6.0) | 98.8% (98–99) | 99.9% | 0.0% |
| | **in the app** | 6.0 (5.0–6.0) | 98.7% (98–99) | 99.9% | 0.0% |
| End of that vowel | Praat's method | 34.8 (31.6–38.2) | 29.9% (27–33) | 64.9% | 6.6% |
| | MFA | 14.0 (13.0–14.0) | 85.7% (83–88) | 99.6% | 0.1% |
| | **in the app** | 14.0 (13.0–14.5) | 86.0% (84–88) | 99.6% | 0.1% |

**Where it is not better.** The first word starts 26.9 ms early in the median, only 26% within 20 ms. Praat's method, with the silence separated by loudness as Parla does it, has 7.5 ms and 72%, but is more than 0.1 s off in 16% of
the sentences, MFA's method in none. After a pause in a sentence, words start 28 ms early (Praat's method: 51 ms). The last word ends within 20 ms in 37.5%, with Praat's method and the silence separated in 42.5%.

What these numbers cannot show: accents, voices of patients, children except in single words, and texts that differ from what was said were not measured. The recordings are read speech. The authors name other
corpora than these for the training of the model.

### Words that the dictionary does not have

What eSpeak would say is one of the dictionary's pronunciations for 59.4% of 8,788 of its own words (every twentieth), without regard to stress; 10.5% of the phones are wrong. To see what this does to
boundaries, everything was aligned once more as if the dictionary were empty: starts of words within 20 ms 73.0% instead of 73.5% (difference -0.4, -1.8 to +1.1), phones 87.6% instead of 88.0%, starts of vowels 98.7% as before. MFA's way, one
noise for each unknown word, would have 13% of the starts of words within 20 ms if all words were unknown.

### Other conditions

80 TIMIT sentences, starts of words, in the app:

| | Within 20 ms | Within 50 ms | Over 100 ms |
|---|---:|---:|---:|
| As they are, 16 kHz | 74.2% | 95.0% | 0.6% |
| At 44.1 kHz | 73.8% | 95.0% | 0.6% |
| At 8 kHz, as on the telephone | 69.8% | 91.0% | 2.6% |
| Clipped, 18 dB too loud | 73.2% | 94.0% | 1.1% |
| White noise, 10 dB below the speech | 56.7% | 76.1% | 9.5% |
| Mean level -57 dB of full scale | 74.3% | 94.8% | 0.6% |
| Mean level -67 dB | 72.7% | 91.8% | 1.8% |
| Mean level -77 dB | 61.9% | 82.9% | 6.1% |

The ten sentences of each speaker as one recording of 25 to 37 s: 68.7% within 20 ms, 94.0% within 50 ms.

## Test recordings

`parity/speech/get_testsets.py` fetches them; nothing is kept in git.

| Set | Contents | Terms |
|---|---|---|
| `timit` | 160 sentences, 16 speakers, words and phones with times | CC BY-NC-SA, as distributed with NLTK |
| `ked` | 450 sentences, one speaker, phones set by hand | research and evaluation |
| `hvd` | 1668 single words, 139 men, women and children, vowel edges set by people | hosted with the author's permission; no licence stated |
| `pvqd_whole` | 40 voices of a voice clinic (PVQD) | CC BY 4.0 |
| `edacc` | 131 turns of conversation, 24 accents (EdAcc) | reported CC BY-SA; we did not find the text of the licence |
| `commands` | Speech Commands, 35 words, 12 each | CC BY 4.0 |
| `babble` | `timit` with six other voices at 5 dB | as `timit` |

## Not answered

- Whether a neural voice would be a better reference for the aligner than eSpeak.
- Time and memory on a phone; WebGPU.
- Languages other than English. TinyASR's makers offer weights for 75; none was tested.

## To repeat

`get_testsets.py WORKDIR` and `get_models.sh WORKDIR`; `bun parity/speech/browser/run.ts WORKDIR texts CANDIDATE`, or `speed` instead of `texts`; `score_words.py WORKDIR`.
For the rest, the first lines of `certainty.py`, `score_given.py` and `score_boundaries.py` say which program in `crates/parla-transcribe/examples` or which Praat script gives
their input. Speed in the app: `bun web/scripts/bench-transcribe.ts` and `bench-mfa.ts`.

For MFA: `parity/mfa/dump_reference.py` and `align_alone.py` run the real one; `crates/parla-mfa/examples/compare.rs` and `align_set.rs` run Parla's (`--app` as in the app); `same.py` compares
two results, and `score.py` compares them with people's.
