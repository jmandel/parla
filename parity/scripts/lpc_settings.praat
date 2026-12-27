# Included by measure_lpc.praat. To LPC (autocorrelation), (covariance), (burg),
# (marple) and (robust), in that order, each with these settings, of the sound resampled to `rates#`; 0 = as it is.
methods$# = { "autocorrelation", "covariance", "burg", "marple", "robust" }
orders# = { 10, 16, 7 }
rates# = { 11000, 0, 8000 }
windows# = { 0.025, 0.02, 0.03 }
steps# = { 0.027, 0.05, 0.075 }
emphases# = { 50, 0, 200 }
# For Marple's method.
tolerances1# = { 0.000001, 0.0001, 0.000000001 }
tolerances2# = { 0.000001, 0.001, 0.000000001 }
# For the robust method.
deviations# = { 1.5, 1, 2.5 }
iterations# = { 5, 3, 20 }
tolerances# = { 0.000001, 0.01, 0.0000000001 }

# Makes a Sound of the selected one.
procedure prepare: .setting
    if rates# [.setting] = 0
        Copy: "sound"
    else
        noprogress Resample: rates# [.setting], 50
    endif
endproc

# Makes an LPC of the selected Sound.
procedure analyse: .method, .setting
    .name$ = "To LPC (" + methods$# [.method] + ")"
    .order = orders# [.setting]
    .window = windows# [.setting]
    .step = steps# [.setting]
    .emphasis = emphases# [.setting]
    if .method = 4
        .a = tolerances1# [.setting]
        .b = tolerances2# [.setting]
        noprogress '.name$': .order, .window, .step, .emphasis, .a, .b
    elsif .method = 5
        .a = deviations# [.setting]
        .b = iterations# [.setting]
        .c = tolerances# [.setting]
        noprogress '.name$': .order, .window, .step, .emphasis, .a, .b, .c
    else
        noprogress '.name$': .order, .window, .step, .emphasis
    endif
endproc
