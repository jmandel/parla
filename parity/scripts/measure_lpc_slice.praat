# One frame of a linear prediction, for all settings of lpc_settings.praat, with Burg's method and the covariance method
# (whose filters can be unstable). Lines: a keyword, then the number of the setting, the method and the time; then for
# "spectrum": the resolution, bandwidth reduction and de-emphasis, the number of bins and their distance, then for some
# bins the number (from 0), real part, imaginary part, and dB/Hz; for "tract": the length asked for, and the areas; for
# "special": the damping (glottal, radiation, internal), the length, and the areas; for "unstable": nothing.
form: "Measure LPC slices"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include lpc_settings.praat
resolutions# = { 20, 0, 100 }
reductions# = { 0, 30, 100 }
deEmphases# = { 50, 200, 100000 }
glottals# = { 0.1, 0, 0.2 }
radiations# = { 1, 1, 0 }
internals# = { 1, 0, 1 }
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    original = Read from file: audio$ + "/" + files$# [file]
    peak = Get absolute extremum: 0, 0, "none"
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    if peak > 0
        for setting to size (orders#)
            selectObject: original
            @prepare: setting
            sound = selected ("Sound")
            for method from 2 to 3
                selectObject: sound
                @analyse: method, setting
                lpc = selected ("LPC")
                for place from 0 to 7
                    time = duration * place / 7
                    k = 1 + (place + setting) mod 3
                    start$ = tab$ + string$ (setting) + tab$ + string$ (method) + tab$ + string$ (time)
                    @spectrum
                    # Without coefficients, in silence, Praat crashes on a tract without tubes.
                    selectObject: lpc
                    n = Get number of frames
                    frame = Get frame number from time: time
                    coefficients = Get number of coefficients: max (1, min (n, round (frame)))
                    if coefficients > 0
                        @tract
                    endif
                endfor
                removeObject: lpc
            endfor
            removeObject: sound
        endfor
    endif
    removeObject: original
endfor

procedure spectrum
    selectObject: lpc
    .spectrum = To Spectrum (slice): time, resolutions# [k], reductions# [k], deEmphases# [k]
    .n = Get number of bins
    .dx = Get bin width
    .ltas = To Ltas (1-to-1)
    .line$ = "spectrum" + start$ + tab$ + string$ (resolutions# [k]) + tab$ + string$ (reductions# [k])
    .line$ = .line$ + tab$ + string$ (deEmphases# [k]) + tab$ + string$ (.n) + tab$ + string$ (.dx)
    .step = max (1, .n div 30)
    .i = 1
    while .i <= .n
        selectObject: .spectrum
        .re = Get real value in bin: .i
        .im = Get imaginary value in bin: .i
        selectObject: .ltas
        .db = Get value in bin: .i
        .line$ = .line$ + tab$ + string$ (.i - 1) + tab$ + string$ (.re) + tab$ + string$ (.im) + tab$ + string$ (.db)
        .i = .i + .step
    endwhile
    appendFileLine: out$, .line$
    removeObject: .spectrum, .ltas
endproc

procedure tract
    .length = 0.12 + 0.05 * k
    .tract = 0
    selectObject: lpc
    .tract = nocheck To VocalTract (slice): time, .length
    if .tract = 0 or .tract = undefined or selected () = lpc
        appendFileLine: out$, "unstable", start$
    else
        @areas
        appendFileLine: out$, "tract", start$, tab$, string$ (.length), .line$
        removeObject: .tract
        selectObject: lpc
        .tract = nocheck To VocalTract (slice, special): time, glottals# [k], radiations# [k], internals# [k]
        if .tract <> undefined and selected () <> lpc
            .length = Get length
            if .length <> undefined
                @areas
                appendFileLine: out$, "special", start$, tab$, string$ (glottals# [k]), tab$, string$ (radiations# [k]), tab$, string$ (internals# [k]), tab$, string$ (.length), .line$
            endif
            removeObject: .tract
        endif
    endif
endproc

procedure areas
    .line$ = ""
    selectObject: tract.tract
    .matrix = To Matrix
    .n = Get number of columns
    for .i to .n
        .line$ = .line$ + tab$ + string$ (object [.matrix, 1, .i])
    endfor
    removeObject: .matrix
    tract.line$ = .line$
endproc
