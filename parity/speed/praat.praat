# Times Praat's analyses of one sound file: the best of several runs, in ms, and one resulting value to compare.
# praat --run praat.praat FILE.wav THREADS SLOWRUNS; THREADS is 1, or 0 for all cores. See README.md.
form: "Time analyses"
  sentence: "file", ""
  integer: "threads", "0"
  integer: "slowruns", "2"
endform
if threads = 1
  Debug multi-threading: "no", 1, 0, "no"
else
  Debug multi-threading: "yes", 0, 0, "no"
endif
s = Read from file: file$
procedure t: .name$, .runs, .cmd$
  .best = 1e9
  for .i to .runs
    selectObject: s
    stopwatch
    if .cmd$ = "fac"
      .o = noprogress To Pitch (filtered autocorrelation): 0, 50, 800, 15, "no", 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
    elsif .cmd$ = "rcc"
      .o = noprogress To Pitch (raw cross-correlation): 0, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
    elsif .cmd$ = "for"
      .o = noprogress To Formant (burg): 0, 5, 5500, 0.025, 50
    elsif .cmd$ = "int"
      .o = noprogress To Intensity: 100, 0, "yes"
    elsif .cmd$ = "spe"
      .o = noprogress To Spectrogram: 0.005, 5000, 0.002, 20, "Gaussian"
    elsif .cmd$ = "har"
      .o = noprogress To Harmonicity (cc): 0.01, 75, 0.1, 1
    else
      .p = noprogress To PowerCepstrogram: 60, 0.002, 5000, 50
      .v = Get CPPS: "yes", 0.02, 0.0005, 60, 330, 0.05, "parabolic", 0.001, 0, "Straight", .cmd$
      .o = .p
    endif
    .d = stopwatch
    .best = min (.best, .d)
    selectObject: .o
    if .cmd$ = "fac" or .cmd$ = "rcc"
      .v = Get mean: 0, 0, "Hertz"
    elsif .cmd$ = "for"
      .v = Get mean: 1, 0, 0, "hertz"
    elsif .cmd$ = "int"
      .v = Get mean: 0, 0, "energy"
    elsif .cmd$ = "har"
      .v = Get mean: 0, 0
    elsif .cmd$ = "spe"
      .v = 0
    endif
    removeObject: .o
  endfor
  appendInfoLine: .name$, tab$, fixed$ (.best * 1000, 0), tab$, fixed$ (.v, 6)
endproc
@t: "pitch, default", 5, "fac"
@t: "pitch, raw cc", 5, "rcc"
@t: "formants", 5, "for"
@t: "intensity", 5, "int"
@t: "spectrogram", 5, "spe"
@t: "harmonicity", 5, "har"
@t: "CPPS, Robust", slowruns, "Robust"
@t: "CPPS, Least squares", slowruns, "Least squares"
@t: "CPPS, Robust slow", 1, "Robust slow"
