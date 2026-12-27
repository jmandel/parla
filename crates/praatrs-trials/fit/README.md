# What the suggestions rest on

Two small models have weights fitted to measurements made by hand. Everything else (doubts, groups, fixes) follows rules in
`src/review.rs` and `src/fixes.rs`.

| File | Model | Weights in |
|---|---|---|
| `edges.py` | where a vowel begins and ends: a linear score of levels in four bands and of voicing beside each moment | `src/edges.rs` |
| `orders.py` | whether the value at an LPC order is within 10 % of the truth: a logistic model of 14 numbers about the track and the spectrum | `src/order.rs` |

## Data

Hillenbrand, Getty, Clark & Wheeler (1995), "Acoustic characteristics of American English vowels", J. Acoust. Soc. Am. 97: 139 men, women
and children who say 12 words of the form h-vowel-d; edges and formants measured by hand. The recordings and tables were on
homepages.wmich.edu/~hillenbr/voweldata.html, and are in the Internet Archive (`men.zip`, `women.zip`, `kids.zip`,
`bigdata.dat`, `timedata.dat`). They are not in this repository. To repeat, unpack the three archives into `FOLDER/wav`, put the two tables beside it,
and

    cargo build --release -p praatrs-trials --example hillenbrand
    target/release/examples/hillenbrand contours FOLDER > contours.tsv;  python3 fit/edges.py contours.tsv
    target/release/examples/hillenbrand orders FOLDER > orders.tsv;      python3 fit/orders.py orders.tsv

All results below are for talkers that the fit did not see (five parts, divided by talker). The final weights use all of them.

## Edges

Error against the hand marks, 1668 vowels. The threshold is free-speech's (0.0271), with recordings scaled to a vowel level of 0.05.

| | Onset: median, 90 %, within 20 ms | Offset |
|---|---|---|
| suggested | 2, 4 ms, 99.8 % | 3, 9 ms, 98.2 % |
| threshold | 4, 20 ms, 90 % | 26, 129 ms, 26 % |
| threshold, recording 6 dB louder | 10, 63 ms, 62 % | 84, 206 ms, 3 % |
| threshold, recording 6 dB softer | 3, 8 ms, 98 % | 16, 25 ms, 74 % |

The least certain tenth of the offsets has 88 % within 20 ms, the others 99 %.
These words all begin with /h/ and end in /d/. Other words may do worse.

## LPC order

Share of values more than 10 % off in F1 or F2 (the median over the middle half of the vowel, against the hand-measured one):

| Order | Men | Women | Children |
|---|---|---|---|
| 13, free-speech's default | 20 % | 60 % | |
| usual for the voice: 12, 10, 9 | 7.6 % | 6.1 % | 7.4 % |
| suggested for each talker, from 12 vowels | 2.2 % | 3.7 % | 6.1 % |
| suggested for each vowel, from one repetition | 1.9 % | 4.2 % | 4.4 % |
| the best for each talker, by the truth | 0.7 % | 2.6 % | 4.2 % |

The estimated probabilities agree with the results: of values said to be right with 0.9 to 1.0, 97 % are; with 0.7 to 0.8, 80 %; with 0.4 to 0.5, 48 %.

(The fit used a pitch floor of 75 Hz; the program uses 60 Hz since low creaky voices need it.)

## Whole sessions with known truth

`examples/evaluate.rs` on three generated sessions of 240 trials (tools/trials-example), each with about 20 planted errors: no response, cough,
bump, cut off, clipped, very quiet, wrong word, second attempt, another voice. "Accepted" = the suggested orders, thresholds and edges, and
nothing else. "To find" = trials to be left out, or with a value more than 10 % off. The rules for doubts were tuned on A. Earlier versions of B
and C, with the same voices, led to three corrections: the pitch floor, doubts at a wrong LPC order, second attempts. The sessions were then
generated again with fewer faults of their own, and measured once, without any further change. So B and C are not tuned on, but not wholly
unseen either.

| | A: woman, 1 vowel | B: man, 3 vowels | C: woman, 3 vowels |
|---|---|---|---|
| Suggested order; share of its values more than 10 % off | 10; 2.6 % | 11, 11, 11; at most 2.1 % | 10, 10, 10; 0 % |
| Values more than 10 % off: free-speech's defaults, then accepted | 55 %, 3.0 % | 19 %, 0.9 % | 79 %, 0.9 % |
| To find | 17 | 14 | 10 |
| Queue: trials, found, false | 23, 11, 12 | 38, 12, 26 | 25, 9, 16 |
| check_dataVals on the same tracks: trials, found, false | 16, 6, 10 | 22, 7, 15 | 19, 7, 12 |
| Left over among trials outside the queue: more than 10 % off, more than 5 % | 1.9 %, 23 % | 0 %, 4.5 % | 0 %, 7.9 % |
| The same among trials that pass check_dataVals | 2.7 %, 22 % | 0 %, 5.2 % | 0 %, 9.2 % |

(The last two rows leave out trials that should be excluded.) So the queue finds more than check_dataVals, and also raises more false alarms.

What the queue misses:

- 3 of the 9 wrong words, whose vowel is the same or nearly so: only listening finds them;
- two coughs that moved the value by 11 %;
- on A, values 12 to 13 % off that lie within the speaker's own variation.

On A nearly a quarter of the values stay more than 5 % off, probably because that voice has a strong lowest harmonic, which draws F1. No suggestion
here repairs that.
At a wrong order (free-speech's 13 for the women) nearly every trial is in the queue, and nearly all of them rightly so: choose the order first.

These voices are synthetic and steadier than people.

The session that comes with the page (web/samples/session.zip, a third woman's voice) was measured once, after everything: 36 % of the values are
more than 10 % off with free-speech's defaults, 3.1 % once the suggestions are accepted; of 18 trials to find, the queue (19 trials) has 11 and check_dataVals (15 trials) has 6;
2.3 % of the values left outside the queue are more than 10 % off.

## Real recordings

No public session was found that has everything: words, the recordings, and marks set by a lab's staff. So how often the suggested orders and
edges agree with an analyst's is **not known**. What could be tested, with files that their authors have published and that are not kept here:

- **Words, without recordings** (osf.io/78z93; two participants of an adaptation experiment, 890 trials, 9 vowels; values and marks by the lab).
  The staff left out 3 trials. Of the 887 that they kept, the rule "unlike the nearby repetitions" would put 13 (1.5 %) into the queue, all because of
  F1 or F2, none because of the duration.
  In the kept trials no formant steps by more than 200 Hz and none is missing.
- **A held vowel of about 3 s, with recordings** (osf.io/pgrbe, CC BY 4.0; two participants, 97 and 198 trials). This is not what the suggestions are
  made for, and the queue was of no use at first: every trial was in it. After corrections (vowels of any length, long vowels as the
  usual case, breaks that most trials have) it still holds 63 % of the trials of one participant. Of 10 that were looked at, 3 deserved it (F2 lost, or
  the vowel broken into pieces); of 10 outside it, all had right values, though 4 had marks around only a part of the vowel.
- The other participant's recordings have a steady hum with overtones every 500 Hz. F2 was found on the one at 1500 Hz in nearly every trial, by
  Audapter as well, and order 12 was recommended with a confidence of 0.91. Smooth tracks that agree with each other are not proof. The
  program now compares the level at F1 and F2 with that of the room between utterances; this puts 88 of the 97 trials into the queue, with that reason.
  The recommendation itself still does not know about it.
