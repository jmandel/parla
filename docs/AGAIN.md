# "Say that again?": an experiment with its own app

A demonstration of what a laboratory gains from an app made for one study: `again.html` records a whole experiment on one device (phone, tablet or laptop) in
about six minutes, and the study's own analysis opens on the same device, on these recordings. Nothing is sent anywhere. Chosen by the owner on 27 December 2026.

## The question

When a device mishears you, do you repair the sound that it got wrong, or do you only speak more clearly?

You say "bed". The screen answers "I heard BAD", another time "I heard BID", and you say it again. If the repair is aimed, the second "bed" moves away from "bad" after the one and away
from "bid" after the other: in opposite directions. If you only speak more clearly, both move alike. So the difference between the two cancels everything general: louder, slower, clearer.

What is known (sources at the end). Repeats to a device that misheard change some vowels a little (about 1% in F2, Cohn & Zellou 2021), but there each word had one fixed wrong answer, so aimed
and general change could not be told apart. For consonants, corrections are aimed at the error (Buz et al. 2016; Garnier & Dohen 2025). For vowels with a neighbour on each side we found no
study; Schertz 2013 and Ohala 1994 could not be opened and have to be read before anyone claims that this is new. Beach & Niziolek 2024 found that vowels move away from a word that is only
*read*; so a positive result would not yet show that being misheard is the cause. The page says so, and names the control that a full study needs.

**What one session can show.** Speaking more slowly and clearly on the second try is a large effect and shows in one person. The aimed part is expected to be 3 to 6 mel, and one session is
uncertain by some 25 mel or more: a study needs about 60 people. The app shows the interval, never a verdict about one person.

## The session

The screen says truthfully: "This page will show you words to say. Sometimes it gets a word wrong. Then say it again." No recogniser listens, and the answers follow a random list that is
fixed at the start. At the end the page says so, and why.

| Part | Cards | Recordings |
|---|---|---|
| Check | silence for 2 s, then one word: noise, level, clipping | 1 |
| 1 Read | bed bid bad, head hid had, dead did dad, twice each, in random order; the sentence | 19 |
| 2 Say it | 24 times an *e* word is misheard: 12 as the *i* word, 12 as the *a* word; 4 "Sorry?"; 18 heard right, 12 of them *i* and *a* words. The sentence, "Sorry?", and again | 46 + 28 + 2 |
| 3 Clearly | "as clearly as you can, as if to someone who hears badly": the nine words twice; the sentence | 19 |

The sentence: "Dad said the bed by the door is bad." Two misheard cards of the same word never follow each other; the order is made anew for each session from a number that is saved.

One tap starts; then no hands are needed. A card appears, recording runs all the time, the end of the word is found from the sound, the answer comes after 0.7 s, then the next card. "Pause" and "Again" are always there.
Faults of the recording are caught at once and the card returns later: nothing said, clipped, cut off, too much noise. A word that sounds wrong is never refused. Everything is kept in the
browser after every card; an interrupted session goes on where it stopped.

Raw samples: echo cancellation, noise suppression and automatic gain off, and what the browser really did is saved. Android keeps some gain control, so level is shown with that warning and is not a main measure.
Bluetooth microphones are pointed out before the start.

## The analysis app

Made for a member of the study's staff, on whatever screen the session was recorded on. Four views; on a phone one below the other or as tabs.

1. **Check** (first; a count, "9 to check", or "Nothing to check"). One recording at a time: it plays, the vowel's edges and tracks over the spectrogram, the likely fixes computed and drawn. Keep, choose a
   fix, move an edge, leave out with a reason. Only faults of the *measurement* are asked about: a jump in a formant, no clear edge, noise, clipping. "Unlike the others" is not a reason, as it may be the
   result. **Hidden: part, what the screen had answered, first or second try, and all values.**
2. **This session.**
   - *What changed the second time*: each pair of tries joined, for duration, pitch, vowel, spectral tilt. The scale is the person's own: 0 = as in part 1, 100 = as in part 3, "clearly".
   - *Aimed or not*: the second tries on the person's own line from *i* to *a*, those after "BID" above, those after "BAD" below; the difference with its interval, and the same for the first tries, where it has to be nothing.
   - *The vowels*: the nine words in the vowel plane, first tries, second tries, clear ones.
   - *The sentence*, three or four times: words aligned under each other, with pitch, pauses and length.
   - Click anything to hear it, and to open the recording in Parla.
3. **Everyone on this device**: a line for each session, the estimate over all with its interval, and how many people would be needed for an answer. Names are codes.
   **Example group**: 24 *simulated* people, apart from the real ones, never averaged with them, marked in every picture and every exported row. Which of three worlds they come from
   (no change, only clearer, aimed as well) is drawn at random and shown only after the visitor has said what the data show.
4. **Save**: a ZIP with recordings, TextGrids, one table with a row per try, settings, the random list, a log from which `parla` or the page makes the same table again, and a methods paragraph with the real counts.
   Opening such a ZIP continues the work. Delete a session, or everything.

Results are shown three ways at once where they may differ: as the software measured, as checked, and without all doubtful tries. The results of a session can be opened before all is checked, but the log says when.

## Measures, fixed beforehand

- The vowel between its edges, F1 and F2 as the median of its middle half, one LPC order for a person, in mel, tracks as in Trials.
- The line: from the mean of a person's first-try *i* words to that of their *a* words, for each frame (b_d, h_d, d_d) if there are enough, otherwise for all. Position is the projection on it; if the
  two ends are closer than twice their spread, no line is drawn and the app says so.
- Aimed: mean position after "a" answers minus after "i" answers, per frame, then averaged; bootstrap interval over tries for one person, over people for a group. Positive = away from what was heard, defined once in the code
  and tested with planted data.
- General: second minus first try, as a share of clear minus read.

Everyone is compared with themselves, never with a norm. It has to work with accents, small voices and speech disorders; where the nine words are not distinct for a person, the general part still is.

## A second laboratory

All that belongs to this study is in one file, `web/src/again/study.json`: words, neighbours, parts, counts, texts, measure. A Spanish example (*peso, piso, paso*) is there as a test that nothing else is tied to English, except the language of the aligner.

## Without a microphone

An example session with sound, simulated, marked as such, so that every view can be tried at once.

## What is left out, and why

No delivery to a server, no accounts, no reminders: one device. The control for merely reading the wrong word. A judgement by listeners. Real participants: this is a demonstration, not a study, and a study needs an ethics board.

## Sources

Cohn & Zellou 2021 https://doi.org/10.3389/fcomm.2021.675704 · Buz, Tanenhaus & Jaeger 2016 https://doi.org/10.1016/j.jml.2015.12.009 · Garnier & Dohen 2025 https://doi.org/10.1016/j.specom.2025.103251 (abstract) ·
Wedel et al. 2018 https://doi.org/10.1016/j.jml.2018.01.001 (second hand) · Schertz 2013 https://doi.org/10.1016/j.wocn.2013.03.007 (not read) · Beach & Niziolek 2024 https://doi.org/10.1080/02643294.2024.2315831 · on phones: Zhang et al. 2021 https://arxiv.org/abs/2103.01059 (abstract), Sanker et al. 2021 https://lingbuzz.net/lingbuzz/005748
