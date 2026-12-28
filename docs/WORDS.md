# Words: finding and aligning them

Aim: a person opens or records speech and gets words and phones labelled without typing or adjusting anything, and can correct every step. Two
parts, usable apart: **align** given words with the sound, and **transcribe** to get the words.

Praat 7.0.04 has both: Align interval speaks the text with eSpeak NG and warps that onto the recording (`dwtools/SpeechSynthesizer_and_TextGrid.cpp`,
`fon/TextGrid_Sound.cpp`), and Transcribe interval runs Whisper models, which the user has to download and install (`fon/SpeechRecognizer.cpp`).

## What a person sees

- One command, **Label words**, for the selection or the whole recording. Without text, it transcribes first; with text, typed or in an interval
  of a tier, it only aligns. The result is a tier of words and one of phones, ordinary tiers that can be edited, undone and exported.
- The words that were heard appear in a line that can be corrected; Enter aligns again.
- Where the recogniser was unsure, the other readings are offered at that word, the best fitting first. Nothing is hidden: labels that a machine
  made are marked as such until someone edits or confirms them.
- What needs a download says its size before it starts, once; after that it works offline. Sound never leaves the device.
- Batch: label all files. Trials: say which trials seem to hold another word than the expected one, for a person to check. Never exclude one by itself.

## Record, see the words, correct: the first demonstration

This comes before everything else that is under way.

1. **Record.** Pitch and level move while one speaks, as now. **Stop.**
2. The recording is there at once with its analyses, as now. The words follow within a few seconds, then their boundaries and phones, without a tap: "Finding the words", with a way to stop.
   The first time, the page asks once: "Find the words in recordings automatically? 35 MB, downloaded once. The sound stays on this device." The answer is kept and can be changed in the settings. While
   the download runs, one can already work.
3. **Correct.** The text stands in one line above the tiers. Change a word there, Enter: only the part around it is aligned again, in well under a second. Or click a word in the tier and type. Words that the
   recogniser was unsure of are marked by a dotted underline; a click offers other readings, if there are any.
4. **Adjust.** Drag a boundary: the measurements of the word or phone follow while dragging. What a person has moved stays where it is when the rest is aligned again.
5. **Evaluate.** Click a word or phone: it plays, and its pitch, formants, length and voice are at the right. "Vowels" shows the vowels of the recording in the plane, "Measurements (CSV)" one row for each word or phone.

The same for an opened file, by "Label words". If no words are found, or the sound is not speech, it says so and leaves an empty line of text to type in. Every step can be undone. On a phone as well.

Measured from Stop, on a laptop, for 10 s of speech: words within 3 s, boundaries within 4 s. On a phone from 2022: to be measured, target 10 s.

## Parts

1. **Praat's aligner.** The same boundaries as Praat: done, see below.
2. **A recogniser.** Small, for the browser, with a licence that allows distribution with GPL software. Chosen by measurement: word errors on
   recordings that were not in its training as far as that can be known, download, time and memory in one thread without cross-origin isolation (GitHub Pages
   cannot set its headers).
3. **Several readings.** The recogniser's best few, each aligned and scored against the sound.
4. **A better aligner than Praat's**, only if measured to be better against boundaries placed by people. Praat's method stays available and
   comparable. Done for English: the method of the Montreal Forced Aligner, see the end.

## Rules

Those of [SPEC.md](SPEC.md). Praat's method is compared with Praat, natively and in WebAssembly, without exceptions. Learned models cannot be
compared with Praat: their quality is measured against people's labels, and the pages say how good they are and on what. Models are fetched by checksum at
build time, not kept in git. The app opens as fast as before: none of this is loaded until it is used.

## Praat's aligner

`crates/parla-core/src/align.rs` with Praat's copy of eSpeak NG ([third_party/espeak-ng](../third_party/espeak-ng/README.md)). `parla align
speech.wav --text "..."` writes a TextGrid.

How it works: silence at the start and end of the recording is left out, by loudness. eSpeak speaks the text, about as fast as the speaker.
12 MFCC every 5 ms describe both sounds; dynamic time warping finds which moments correspond, and the times of the synthesiser's words and phones move
with them. Then pauses are divided among the words and phones around them.

**Agreement.** Every step has Praat's bits: samples, trimmed times, coefficients, distances, path, boundaries. The stored comparison has 38 cases (recordings
with texts that fit or do not, one word, numbers, punctuation, pauses, Spanish; four sampling frequencies), natively and in WebAssembly. A larger one of
5000 random parts of recordings with random texts had 370,000 boundaries: no difference at all. It has to be the same bits: in digital silence many paths cost
the same, and rounding decides.

### Habits of Praat's method

None is improved silently.

- **The first word begins with the interval and the last ends with it**, silence included. The result here also has `sounding`, the times between which there
  is sound. With `--separate-silence` (`separateSilence` for the app) the silences get intervals of their own. That is a difference from Praat and is
  not the standard.
- A pause between words is divided in the middle, between phones at the boundary of the words. So no pause is ever visible.
- eSpeak joins some words: "of a" is one label. It divides others: "3.5%" is "3", ".5", "%". Punctuation stays with the word.
- The phones are those of the synthesiser, not of the speaker. Around a foreign word, eSpeak names the language as if it were a phone, such as "(en)"; names
  have at most 8 bytes, so that some of these are cut off.
- A text that does not fit the sound is aligned all the same, and so is noise. There is no measure of fit. The mean distance along the path
  (`Warp::distance`) could become one.
- **eSpeak never speaks a text twice in the same way.** It goes on in a table of variations of the pitch where the text before stopped, so in Praat the second
  "Align interval" of a session differs from the first: in the stored cases mostly by less than 3 ms, but by more than 25 ms at one
  boundary in twenty, and by up to 0.13 s. Parla always
  gives what Praat gives right after it has started, so the order of the intervals does not matter.
- Praat tries up to five times if a word gets no time at all. In 5000 random cases that never helped.
- Two channels are refused; Parla takes their mean. Less than about 0.06 s of sound makes Praat write outside its memory, which sometimes ends it; here it gives
  the same result without that.

How good the method is, against boundaries set by people: part 4 above and `docs/speech-models.md`.

### Speed and size

One core, Ryzen 3600, 16 and 44.1 kHz:

| | Praat | Parla | Parla in WebAssembly |
|---|---|---|---|
| Sentence of 2 s | 38, 63 ms | 13, 20 ms | 20, 32 ms |
| A minute | 8.5, 11.1 s | 1.1, 1.6 s | 1.5, 2.1 s |

The browser loads 0.74 MB when someone aligns for the first time: aligner 124 KB, eSpeak NG 154 KB, its common data 351 KB, English 105 KB
(Spanish 22 KB), and a small worker. From then on 0.1 s pass until the first sentence is aligned.

**Long recordings.** Time and memory grow with the square of the length. Praat needs 24 bytes for every pair of frames: 3.2 GB for a minute, 86 GB for five. Here pairs
that the path cannot reach are left out, and the others take 2 bits: 7 MB for a minute, about 0.7 GB and a minute of time for ten (an estimate). Longer ones are refused with the advice to
divide them. Proposal: divide at pauses of more than about 0.3 s whose place in the text is known, which part 2 tells, and align each piece as
an interval of its own. That is what a person does in Praat, and gives Praat's result for each piece. A band around a coarse path would be quicker for one long piece, but may
give another path than Praat.

### For the app

One function of the engine (`web/src/engine/types.ts`), and two beside it (`web/src/engine/align/index.ts`):

```ts
await alignDownload(language)                            // bytes still to load, from the built files; 0 if they are kept
const { words, phones, sounding } = await engine.align(id, from, to, text, {
  language,                                              // from ALIGN_LANGUAGES: { code, name }
  separateSilence: false,                                // true: not as Praat
  progress: (p) => {},                                   // { step: "download", loaded, total }, then { step: "align" }
  signal,                                                // stops at once; the promise is rejected with a SupersededError
  into: { grid, tier, interval },                        // also gives `grid`, with the tiers "NAME/word" and "NAME/phon" as Praat makes them
});
```

`words` and `phones` are interval tiers from `from` to `to`, without gaps, in the time of the recording. Several calls are done one after the other. A
worker of its own is started at the first call. The files end in `.gz`: the service worker does not fetch these with the rest of the site, but keeps them for use offline
once a page has loaded them.

A recogniser should give the same: words in order, each with the text that was heard, and may leave out `phones`. To align its words, join
their texts with spaces.

## The method of the Montreal Forced Aligner

`crates/parla-mfa`, for English. The Montreal Forced Aligner (MFA) knows how each phone sounds between its neighbours from 1000 hours of speech, and finds the
places for the phones of the text that make the recording most probable. Parla has its alignment in Rust, with its model `english_us_arpa` 3.0.0 in a packed
form. Against boundaries set by people it is much better than Praat's method, and equal to MFA itself: [speech-models.md](speech-models.md#boundaries-mfas-method).
Praat's method stays: it knows many languages, and it gives what Praat gives.

How it works, as in MFA's program `mfa align_one`:

1. The sound at 16 kHz gives 13 cepstral coefficients every 10 ms, less their mean over the recording. Seven frames at a time go through a linear transform to 40 features.
2. The words of the text are looked up in MFA's dictionary, which has 199,860 words and says how probable each pronunciation is, and a silence before and after it. All
   pronunciations, with and without silences between the words, make a network of the model's states. Each state is a mixture of Gaussians, chosen from 5,912 by the phone and the phones beside it.
3. The best path through the network is searched frame by frame. A phone starts where its first frame starts, so boundaries are multiples of 10 ms.

There is only one pass. `mfa align` adapts to the speaker and aligns a second time, but only if the speaker has more than 5 s of speech, and for a single recording that brings nothing.

**Noise.** The model was trained on sound with a little random noise, one unit of 16 bits, and MFA adds the same before it computes the coefficients. Parla does it too, in the copy
from which it computes, never in the recording. Without it, recordings with digital silence are aligned badly, or not at all. The random numbers are those of the C library that MFA
uses, and they start anew for each alignment. So the same sound always gives the same result, whatever was aligned before, natively and in WebAssembly, and it is the
result of `mfa align_one`. One consequence: a cut or shifted copy of a recording gets other noise, so that a boundary may move by a frame of 10 ms.

**Agreement with MFA.** With the full model, all 396 phones of 15 recordings have the starts that MFA 3.4.5 gives, with its noise and without. In three larger sets, 1,926 of the
1,927 recordings that MFA aligns are the same in every phone; the numbers and the reason for the other one are in speech-models.md. `crates/parla-mfa/tests/mfa.rs` compares the sample
recordings, and `web/src/engine/mfa/mfa.test.ts` shows that WebAssembly gives the bits of the native program.

### Different from MFA, on purpose

- **Words that the dictionary does not have get phones.** MFA takes such a word for one noise (`spn`). Parla asks eSpeak how it would say it and gives the model one or two
  pronunciations for each vowel that could have the stress. These words are named in `unknown`, so that the page can say so. Their phones are a guess: of the
  dictionary's own words, eSpeak has 59% right without regard to stress, and 10% of the phones wrong. Boundaries hardly suffer from that.
- **Numbers and signs** such as "3.5%", "$5" or "&" go to eSpeak whole, which says them as words. MFA leaves numbers unknown and drops signs. eSpeak says "$5" in the order in which it is
  written, and it cannot know how somebody has read "1984". Writing numbers as words is safer.
- **Words in round brackets are words.** MFA takes everything in brackets for a noise. Here only square, curly and angle brackets mean that: "[laughs]".
- **The labels are those of the text**, with capitals and punctuation. MFA divides "well-known" into two words if the dictionary has only these. Here it stays one label.
- **The search is wider** (beam 40, then 200, then everything, instead of 10, then 40). MFA's narrow search sometimes loses the path that is the best by its own measure. So there is a result for
  every text that has no more phones than the recording has frames.

### Weak sides

- The first word starts 26 ms early in the median, and a word after a pause 28 ms early. The last word ends 20 ms late, vowels before "d" 14 ms late.
- A text that does not fit is aligned all the same. `likelihood` says something about that: in clear recordings about -47 with the right text (99% above -54), with another text about -57.
  Noise lowers it as well, so it is no verdict.
- Speech in a recording so quiet that its mean level is below about -65 dB of full scale loses accuracy, because the noise is always equally loud.
- English only, with American pronunciations.

### Speed and size

The browser loads 7.6 MB when somebody uses it for the first time: the model 6.1 MB, the dictionary 1.4 MB, the program 91 KB; and 0.6 MB for eSpeak, unless Praat's method has brought it. One thread,
Chromium, Ryzen 3600, as in the app, with files loaded:

| | MFA's method | Praat's method |
|---|---|---|
| 2 s | 47 ms | 21 ms |
| 10 s | 0.15 s | 0.10 s |
| 30 s | 0.42 s | 0.33 s |
| 60 s | 0.82 s | 0.79 s |
| 2 minutes | 1.6 s | not measured |
| 5 minutes | 4.1 s | not measured |

The first use takes 0.3 s more, to unpack the files. The memory of the program is 72 MB up to 2 minutes and 117 MB for 5. A text that has nothing to do with the sound takes longer:
30 s of noise or of a hum with 250 words took about 10 s. `bun web/scripts/bench-mfa.ts` repeats this.

### For the app

```ts
await mfaDownload()                                      // bytes still to load; 0 if they are kept
const { words, phones, sounding, unknown, likelihood } = await engine.alignMfa(id, from, to, text, {
  progress: (p) => {},                                   // { step: "download", loaded, total }, then { step: "align" }
  signal,                                                // stops at once; the promise is rejected with a SupersededError
});
await engine.prepareMfa()                                // loads everything ahead
```

`words` and `phones` are tiers as from `engine.align`, with every silence as an interval of its own without a label, also between words. If the method has no answer, the promise is rejected with a
`NoAlignment`, whose message is meant for the user; then Praat's method may have one. Several calls are done one after the other.

A whole recording can be aligned in one piece: time and memory grow only with its length. It need not be divided at pauses.
