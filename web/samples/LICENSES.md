# Sources and licences of the samples

All recordings are natural voices, except the simulated `session.zip`. None are of patients. `make.py` makes every file here from its source, except
this one, `index.json` and `session.zip`.

## CMU ARCTIC

`sentence_woman`, `sentence_man` and everything in `batch/`: speakers slt and clb (women) and bdl (man), US English.
Read by them for speech synthesis; made at the Language Technologies Institute, Carnegie Mellon University, by
John Kominek and Alan W Black. The texts are from books that are out of copyright.

- Source: <http://festvox.org/cmu_arctic/>
- Licence, read on 2026-12-26 in the files `COPYING` of
  [slt](http://festvox.org/cmu_arctic/cmu_arctic/cmu_us_slt_arctic/COPYING),
  [bdl](http://festvox.org/cmu_arctic/cmu_arctic/cmu_us_bdl_arctic/COPYING) (both 2003) and
  [clb](http://festvox.org/cmu_arctic/cmu_arctic/cmu_us_clb_arctic/COPYING) (the same text, 2005).

Changes: the sound files are unchanged. The labels were made automatically at Carnegie Mellon with Sphinx and have not
been corrected by phoneticians. Here they were converted from Festival's utterance files to TextGrid, a tier with only
the vowels was added in `batch/`, and four boundaries that were clearly wrong were moved (listed in `make.py`).
Phones are in the notation of the CMU dictionary (ARPAbet).

| File | Speaker | Prompt | Text |
|---|---|---|---|
| `sentence_woman` | slt | arctic_a0203 | They were following the shore of a lake. |
| `sentence_man` | bdl | arctic_a0203 | They were following the shore of a lake. |
| `batch/*_land` | slt, clb | arctic_a0230 | Do you know any good land around here. |
| `batch/*_hate` | slt, clb | arctic_a0236 | Don't you see I hate you. |
| `batch/*_hands` | slt, clb | arctic_a0240 | Wash your hands of me. |
| `batch/*_old` | slt, clb | arctic_a0379 | How old are you, daddy. |

The licence:


    This voice is free for use for any purpose (commercial or otherwise)
    subject to the pretty light restrictions detailed below.

    ############################################################################
    ###                                                                       ##
    ###                     Carnegie Mellon University                        ##
    ###                         Copyright (c) 2003                            ##
    ###                        All Rights Reserved.                           ##
    ###                                                                       ##
    ###  Permission to use, copy, modify,  and licence this software and its  ##
    ###  documentation for any purpose, is hereby granted without fee,        ##
    ###  subject to the following conditions:                                 ##
    ###   1. The code must retain the above copyright notice, this list of    ##
    ###      conditions and the following disclaimer.                         ##
    ###   2. Any modifications must be clearly marked as such.                ##
    ###   3. Original authors' names are not deleted.                         ##
    ###                                                                       ##
    ###  THE AUTHORS OF THIS WORK DISCLAIM ALL WARRANTIES WITH REGARD TO      ##
    ###  THIS SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY   ##
    ###  AND FITNESS, IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY         ##
    ###  SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES            ##
    ###  WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN   ##
    ###  AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,          ##
    ###  ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF       ##
    ###  THIS SOFTWARE.                                                       ##
    ###                                                                       ##
    ############################################################################
    ###                                                                       ##
    ###  See http://www.festvox.org/cmu_arctic/ for more details              ##
    ###                                                                       ##
    ############################################################################


For clb the notice reads "Copyright (c) 2005".

## VocalSet

`vowel` and `creaky`: trained singers, recorded for research on singing.

- Julia Wilkins, Prem Seetharaman, Alison Wahl, Bryan Pardo: *VocalSet: A Singing Voice Dataset*, version 1.0,
  Northwestern University, 2018, <https://doi.org/10.5281/zenodo.1193957>
- Licence: [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/legalcode),
  read on 2026-12-26 at <https://zenodo.org/records/1193957>: "The Creative Commons Attribution license allows
  re-distribution and re-use of a licensed work on the condition that the creator is appropriately credited."

Changes: a part was cut out and all samples multiplied by 8, since the originals are quiet.

| File | Original | Part |
|---|---|---|
| `vowel` | `male4/long_tones/straight/m4_long_straight_a.wav` | 0.35 to 2.45 s |
| `creaky` | `male11/scales/vocal_fry/m11_scales_vocal_fry_e.wav` | 0.1 to 1.9 s |

## Example session for Trials

`session.zip`: one simulated participant of an altered-auditory-feedback experiment, 240 trials. No person took part.
Made by `tools/trials-example/generate.py`; the README inside describes it.

- Voices: *ljspeech* and, for a remark in the background, *norman*, by Bryce Beattie for Piper. *ljspeech* was trained from
  scratch on the [LJ Speech Dataset](https://keithito.com/LJ-Speech-Dataset/) by Keith Ito, *norman* from scratch on recordings from
  [LibriVox](https://librivox.org). The voices and the recordings are in the public domain. Read on 2026-12-26 at
  <https://brycebeattie.com/files/tts/> and in the model cards of
  [ljspeech](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/high/MODEL_CARD) and
  [norman](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/norman/medium/MODEL_CARD).
- Noises (room, cough, bump, click): computed by the script.
- Licence of the session: [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

Changes to the synthesised words: formants, pitch, level and timing were varied, and errors added on purpose.

## Published vowels (`../vowels/`)

Formant frequencies of vowels from four studies, as the program Praat 7.0.04 contains them (`dwtools/Table_dataSets.cpp`, copyright
1997–2022 David Weenink, 2023, 2026 Paul Boersma; GNU General Public License, version 2 or later). They are distributed here
under Praat's licence, like the rest of this program. The source states no other terms for any of them. The original publications:

- Peterson, G.E. & Barney, H.L. (1952). Control methods used in a study of the vowels. *J. Acoust. Soc. Am.* 24, 175–184.
  According to Praat's source, from a file at the University of Pennsylvania that was made from a print supplied by Ignatius Mattingly in 1990.
- Pols, L.C.W., Tromp, H.R.C. & Plomp, R. (1973). Frequency analysis of Dutch vowels from 50 male speakers. *J. Acoust. Soc. Am.* 53, 1093–1101.
- Van Nierop, D.J.P.J., Pols, L.C.W. & Plomp, R. (1973). Frequency analysis of Dutch vowels from 25 female speakers. *Acustica* 29, 110–118.
- Weenink, D.J.M. (1985). Formant analysis of Dutch vowels from 10 children. *Proc. Inst. Phon. Sci. Univ. Amsterdam* 9, 45–52.
- Hillenbrand, J., Getty, L.A., Clark, M.J. & Wheeler, K. (1995). Acoustic characteristics of American English vowels. *J. Acoust. Soc. Am.* 97, 3099–3111.
