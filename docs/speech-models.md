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

- Whether a small network places boundaries closer to people's than Praat's aligner.
- Whether a neural voice would be a better reference for the aligner than eSpeak.
- Time and memory on a phone; WebGPU.
- Languages other than English. TinyASR's makers offer weights for 75; none was tested.

## To repeat

`get_testsets.py WORKDIR` and `get_models.sh WORKDIR`; `bun parity/speech/browser/run.ts WORKDIR texts CANDIDATE`, or `speed` instead of `texts`; `score_words.py WORKDIR`.
For the rest, the first lines of `certainty.py`, `score_given.py` and `score_boundaries.py` say which program in `crates/parla-transcribe/examples` or which Praat script gives
their input. Speed in the app: `bun web/scripts/bench-transcribe.ts`.
