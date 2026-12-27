# Comparison with the lab's own tools

`regenerate.sh` runs the published MATLAB code of the Speech Motor Neuroscience Group in Octave, unchanged, on a small session made
from the recordings in `../audio`: `waverunner`, `gen_dataVals_from_wave_viewer` and the error rules inside `check_dataVals`
(github.com/carrien/free-speech, MIT), and through them wave_viewer (github.com/carrien/wave_viewer, GPL 2), which calls Praat. Neither
is copied into this repository. The result, `session/`, is a session folder as the tools leave it, written by Octave;
`crates/praatrs-trials/tests/lab.rs` opens it and compares.

`octave/` holds stand-ins for functions of MATLAB's toolboxes that Octave does not have: `hann`, `hilbert`, `readtable`, `spectrogram`
(only its frequency axis is used), `contains`, and `round` to a number of decimals. Octave writes 16-bit audio by rounding down; the comparison, and praatrs, follow it.

`whole_session.sh SESSION WORKDIR` does the same for a whole session: praatrs analyses it at varied settings (edges set or from the
threshold, three pre-emphases, some trials bad) and writes its files; the lab's tools track every trial again from the settings and marks in
these files; then every array is compared. Result for the 240 trials of the first example session: F1, F2, pitch, their times, durations, marks and
settings are equal in every trial; the amplitude differs by at most 5e-13 of values around 1. It takes about ten minutes and is not part of the tests.
