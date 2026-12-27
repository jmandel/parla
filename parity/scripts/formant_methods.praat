# Included by measure_formant_methods.praat: To Formant (keep all), (sl)
# and (robust), in that order, each with these settings. Ceiling 0 = Nyquist.
methods$# = { "keep all", "sl", "robust" }
steps# = { 0, 0.011, 0.023, 0.037 }
formants# = { 5, 5.5, 4, 6 }
ceilings# = { 5500, 5000, 0, 3900 }
windows# = { 0.025, 0.03, 0.02, 0.015 }
emphases# = { 50, 50, 100, 30 }
# For the robust method.
deviations# = { 1.5, 1, 2.5, 1.5 }
iterations# = { 5, 3, 20, 1 }
tolerances# = { 0.000001, 0.01, 0.0000000001, 0.000001 }

# Makes a Formant of the selected Sound.
procedure analyse: .method$, .setting
    .step = steps# [.setting]
    .formants = formants# [.setting]
    .ceiling = ceilings# [.setting]
    .window = windows# [.setting]
    .emphasis = emphases# [.setting]
    if .method$ = "robust"
        .deviations = deviations# [.setting]
        .iterations = iterations# [.setting]
        .tolerance = tolerances# [.setting]
        noprogress To Formant (robust): .step, .formants, .ceiling, .window, .emphasis, .deviations, .iterations, .tolerance
    else
        noprogress To Formant ('.method$'): .step, .formants, .ceiling, .window, .emphasis
    endif
endproc
