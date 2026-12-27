# Questions about formants, for three settings of To Formant (burg). Lines: a keyword, then tab-separated numbers.
# "analysis": time step, number of formants, ceiling, window length, pre-emphasis; "count": the number of the frame,
# from 1, and of its formants; "counts": the fewest and the most; "range": formant, start, end, minimum, its time,
# maximum, its time, two quantiles of the bandwidth; "slope": formant, start, end, curve (1 = exponential plus constant,
# 2 = parabola, 3 = sigmoid plus constant), and Praat's numbers: average slope, R squared, frequency at the start and at
# the end, parameters.
form: "Measure formant queries"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
steps# = { 0, 0.004, 0.021 }
formants# = { 5, 5.5, 4 }
ceilings# = { 5500, 5000, 0 }
windows# = { 0.025, 0.03, 0.02 }
emphases# = { 50, 50, 100 }
curves$# = { "Exponential plus constant", "Parabolic", "Sigmoid plus constant" }
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (steps#)
        selectObject: sound
        formant = noprogress To Formant (burg): steps# [setting], formants# [setting], ceilings# [setting], windows# [setting], emphases# [setting]
        appendFileLine: out$, "analysis", tab$, steps# [setting], tab$, formants# [setting], tab$, ceilings# [setting], tab$, windows# [setting], tab$, emphases# [setting]
        n = Get number of frames
        fewest = Get minimum number of formants
        most = Get maximum number of formants
        appendFileLine: out$, "counts", tab$, fewest, tab$, most
        for i from 0 to 9
            frame = 1 + (i * n) div 10
            count = Get number of formants: frame
            appendFileLine: out$, "count", tab$, frame, tab$, count
        endfor
        froms# = { 0, 0.31 * duration, 0.503 * duration, 0, 0.4 * duration, 0.72 * duration }
        tos# = { 0, 0.72 * duration, 0.504 * duration, 0.02, 0.45 * duration, 0.8 * duration }
        for k to 5
            for range to size (froms#)
                t1 = froms# [range]
                t2 = tos# [range]
                a = Get minimum: k, t1, t2, "hertz", "parabolic"
                b = Get time of minimum: k, t1, t2, "hertz", "parabolic"
                c = Get maximum: k, t1, t2, "hertz", "parabolic"
                d = Get time of maximum: k, t1, t2, "hertz", "parabolic"
                e1 = Get quantile of bandwidth: k, t1, t2, "hertz", 0.5
                e2 = Get quantile of bandwidth: k, t1, t2, "hertz", 0.15
                range$ = tab$ + string$ (k) + tab$ + string$ (t1) + tab$ + string$ (t2)
                appendFileLine: out$, "range", range$, tab$, string$ (a), tab$, string$ (b), tab$, string$ (c), tab$, string$ (d), tab$, string$ (e1), tab$, string$ (e2)
                if k <= 3
                    for curve to 3
                        values# = { undefined }
                        values# = nocheck List formant slope: k, t1, t2, curves$# [curve]
                        line$ = "slope" + range$ + tab$ + string$ (curve)
                        for i to size (values#)
                            line$ = line$ + tab$ + string$ (values# [i])
                        endfor
                        appendFileLine: out$, line$
                    endfor
                endif
            endfor
        endfor
        removeObject: formant
    endfor
    removeObject: sound
endfor
