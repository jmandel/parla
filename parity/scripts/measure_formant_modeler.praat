# FormantModeler: curves through formant tracks, for several ranges, orders and weights. The formants are those of the
# first two settings of measure_formant.praat, so that its output has the points of these curves. Lines: a keyword, then
# tab-separated numbers. "model" gives the number of the formant analysis, the range, the number of tracks, the number
# of coefficients and the step: 0 = as made, 1 to 3 = other weights (one over bandwidth, one over its square root,
# Q), 4 = two parameters fixed, 5 = with another tolerance, 6 = uncertain parameters made zero, 7 = without outliers,
# 8 = the first track alone with equal weights.
form: "Measure formant modeler"
    sentence: "Audio", ""
    sentence: "Output", ""
endform

procedure add: .key$, .values#
    .line$ = .key$
    for .i to size (.values#)
        .line$ = .line$ + tab$ + string$ (.values# [.i])
    endfor
    appendFileLine: out$, .line$
endproc

procedure chi: .info$
    .value = extractNumber (.info$, "Chi squared = ")
    .p = extractNumber (.info$, "Probability = ")
    .n = extractNumber (.info$, "Number of degrees of freedom = ")
endproc

procedure measure: .step
    @add: "model", { setting, t1, t2, tracks, coefficients, .step }
    selectObject: modeler
    points = Get number of data points
    for k to tracks
        rss = Get residual sum of squares: k
        sd = Get formant standard deviation: k
        df = Get degrees of freedom: k
        fixed = Get number of fixed parameters: k
        invalid = Get number of invalid data points: k
        r = Get coefficient of determination: k, k
        s = Get stress: k, k, 0, 1.25
        a = Get model value at time: k, middle
        b = Get model value at time: k, middle + 0.013
        @add: "track", { k, df, fixed, invalid, rss, sd, r, s, a, b }
        for i to coefficients
            value = Get parameter value: k, i
            sd = Get parameter standard deviation: k, i
            @add: "parameter", { k, i, value, sd }
        endfor
        if .step < 2 or .step = 7
            covariance = To Covariance (parameters): k
            line$ = "covariance" + tab$ + string$ (k)
            for i to coefficients
                for j to coefficients
                    c = object [covariance, i, j]
                    line$ = line$ + tab$ + string$ (c)
                endfor
            endfor
            appendFileLine: out$, line$
            removeObject: covariance
            selectObject: modeler
        endif
    endfor
    info$ = Report chi squared
    for k to tracks
        value = extractNumber (info$, "Chi squared (F" + string$ (k) + ") = ")
        p = extractNumber (info$, "Probability (F" + string$ (k) + ") = ")
        n = extractNumber (info$, "Number of degrees of freedom (F" + string$ (k) + ") = ")
        @add: "chi", { k, k, value, p, n }
    endfor
    tail$ = mid$ (info$, index (info$, "complete model"), 10000)
    value = extractNumber (tail$, "Chi squared = ")
    p = extractNumber (tail$, "Probability = ")
    n = extractNumber (tail$, "Number of degrees of freedom = ")
    @add: "chi", { 1, tracks, value, p, n }
    variance = Get variance of parameters: 0, 0, 0, 0
    r = Get coefficient of determination: 0, 0
    s = Get stress: 0, 0, 0, 1.5
    s2 = Get stress: 1, 2, 0, 1.25
    @add: "all", { variance, r, s, s2 }
    if tracks > 2
        d = Get average distance between tracks: 2, 3, "data points"
        m = Get average distance between tracks: 2, 3, "modelled"
        c = Get formants constraints factor: 100, 1200, 0, 5000, 1500
        c2 = Get formants constraints factor: 700, 500, 1700, 1500, 2700
        @add: "tracks", { d, m, c, c2 }
    endif
    # The scores say little that the sums do not, so only some.
    if .step = 0 or .step = 3 or .step = 7
        table = To Table (z-scores)
        for i from 1 to min (points, 20)
            line$ = "scores" + tab$ + string$ (i)
            for k to tracks
                z = object [table, i, k + 1]
                line$ = line$ + tab$ + string$ (z)
            endfor
            appendFileLine: out$, line$
        endfor
        removeObject: table
        selectObject: modeler
    endif
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to 2
        selectObject: sound
        if setting = 1
            formant = noprogress To Formant (burg): 0, 5, 5500, 0.025, 50
        else
            formant = noprogress To Formant (burg): 0.01, 5.5, 5000, 0.025, 50
        endif
        # The whole recording, a part, a short part, one of about four frames, and one of about two.
        froms# = { 0, 0.31 * duration, 0.47 * duration, 0.6 * duration - 0.0125, 0.7 * duration - 0.006 }
        tills# = { 0, 0.72 * duration, 0.47 * duration + 0.05, 0.6 * duration + 0.0125, 0.7 * duration + 0.006 }
        for range to 5
            t1 = froms# [range]
            t2 = tills# [range]
            middle = if range = 1 then duration / 2 else (t1 + t2) / 2 fi
            tracks = if range mod 2 then 3 else 4 fi
            coefficients = if range mod 2 then 4 else 3 fi
            selectObject: formant
            modeler = To FormantModeler: t1, t2, tracks, coefficients - 1
            @measure: 0
            for weighing from 1 to 3
                selectObject: modeler
                if weighing = 1
                    Set data weighing: 0, 0, "One over bandwidth"
                elsif weighing = 2
                    Set data weighing: 0, 0, "One over sqrt(bandwidth)"
                else
                    Set data weighing: 0, 0, "Q-factor"
                endif
                Fit model
                if range <> 2 or weighing = 3
                    @measure: weighing
                endif
            endfor
            selectObject: modeler
            Set data weighing: 0, 0, "One over bandwidth"
            Set parameter value fixed: 1, 2, 30
            Set parameter value fixed: 2, 1, 1400
            Fit model
            @measure: 4
            selectObject: modeler
            Set parameter free: 0, 0, 0, 0
            Set tolerance: 0.5
            Fit model
            @measure: 5
            selectObject: modeler
            Set tolerance: 0
            Fit model
            Set parameter values to zero: 0, 0, 1
            @measure: 6
            Set parameter free: 0, 0, 0, 0
            Fit model
            other = modeler
            modeler = To FormantModeler (process outliers): 0.5
            @measure: 7
            removeObject: modeler
            modeler = other
            selectObject: modeler
            single = Extract DataModeler: 1
            Set data weighing: "Equal"
            Fit model
            @add: "model", { setting, t1, t2, tracks, coefficients, 8 }
            info$ = Report chi squared
            @chi: info$
            r = Get coefficient of determination
            @add: "equal", { chi.value, chi.p, chi.n, r }
            for i to coefficients
                value = Get parameter value: i
                sd = Get parameter standard deviation: i
                @add: "parameter", { 1, i, value, sd }
            endfor
            removeObject: single, modeler
        endfor
        removeObject: formant
    endfor
    removeObject: sound
endfor
