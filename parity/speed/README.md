# Speed beside Praat

Both programs analyse the same minute of speech (`sentence_male.wav` repeated, 44.1 kHz) with standard settings. Reading the file is not counted.

    python3 minute.py ../audio/sentence_male.wav minute.wav
    praat --run praat.praat "$PWD/minute.wav" 1 2       # one core; 0 instead of 1 for all cores
    cargo run --release -p parla-core --example compare_speed -- minute.wav 1
    cd ../../web && bun scripts/bench.ts core           # in the browser, one core

Measured on 2026-12-27 on an idle AMD Ryzen 5 3600 (6 cores, 12 threads) under Linux, with the official build of Praat 7.0.04
(`praat7004_linux-x64v3-barren`), in ms; the best of 5 runs, of 2 or 3 for CPPS, and one run of Praat's "Robust slow":

| | Praat, one core | Praat, all cores | Parla, one core | Parla, all cores | Parla in Chromium, one core |
|---|---|---|---|---|---|
| Pitch, default (filtered autocorrelation) | 410 | 274 | 303 | 180 | 299 |
| Pitch, raw cross-correlation | 7842 | 744 | 690 | 110 | 645 |
| Formants (Burg) | 631 | 433 | 504 | 203 | 551 |
| Harmonicity (cc) | 4293 | 474 | 216 | 38 | 222 |
| CPPS, "Robust slow" | 63342 | 10397 | 1700 | 337 | 2186 |
| CPPS, "Robust" | 5983 | 3558 | 1056 | 266 | |
| CPPS, "Least squares" | 4685 | 3435 | 871 | 252 | |
| Spectrogram | 126 | 21 | 116 | 22 | 196 |
| Intensity | 37 | 38 | 56 | 56 | 46 |

The mean pitch of the minute is the same to all six decimals printed. Means over formants, intensity, harmonicity and CPPS differ slightly from
this build of Praat, for example F1 by 2.4 Hz. That is a difference between builds of Praat: one compiled from the same source for older
processors, with which the tests compare, gives other values than the official one in some 330 of 9592 formant frames, all at least 48 dB below the
loudest. Parla equals it in all of the F1 values but one, in digital silence.
