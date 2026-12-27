# Tracked formants, and Praat's queries of them. Lines: a keyword, then tab-separated numbers. "set" gives the number
# (formant settings as in measure_analyses.praat: set 1, 1 and 2; those of the tracking are repeated in
# crates/praatrs-core/tests/tracking.rs); then "refused" if Praat does not track, or for each frame "frame" with frequency
# and bandwidth of each track, "range" from, to and "at" time, followed by "formant" for each of F1 to F5.
form: "Measure tracked formants"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/tracking"
endform

files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    out$ = output$ + "/" + (files$# [ifile] - ".wav") + ".txt"
    writeFile: out$, ""
    sound = Read from file: audio$ + "/" + files$# [ifile]
    duration = Get total duration
    for set to 3
        appendFileLine: out$, "set", tab$, set
        selectObject: sound
        if set < 3
            formant = noprogress To Formant (burg): 0, 5, 5500, 0.025, 50
        else
            formant = noprogress To Formant (burg): 0.01, 4.5, 5000, 0.03, 60
        endif
        if set = 1
            tracks = 3
            nocheck Track: tracks, 550, 1650, 2750, 3850, 4950, 1, 1, 1
        elsif set = 2
            tracks = 2
            nocheck Track: tracks, 700, 2300, 0, 0, 0, 3, 0.2, 5
        else
            tracks = 2
            nocheck Track: tracks, 400, 1300, 2400, 3500, 4500, 0.5, 2, 0
        endif
        if selected ("Formant") = formant
            appendFileLine: out$, "refused"
        else
            tracked = selected ("Formant")
            table = Down to Table: "no", "no", 1, "no", 1, "no", 11, "yes"
            n = Get number of rows
            for i to n
                line$ = "frame"
                for k to tracks
                    f$ = Get value: i, "F" + string$ (k) + "(Hz)"
                    b$ = Get value: i, "B" + string$ (k) + "(Hz)"
                    line$ = line$ + tab$ + f$ + tab$ + b$
                endfor
                appendFileLine: out$, line$
            endfor
            selectObject: tracked
            @range: 0, duration
            for i to 5
                @range: 0.15 * i * duration, (0.15 * i + 0.3 / i) * duration
            endfor
            for i to 8
                @at: duration * i / 8.7
            endfor
            removeObject: tracked, table
        endif
        removeObject: formant
    endfor
    removeObject: sound
endfor

procedure range: .from, .to
    .to = min (.to, duration)
    appendFileLine: out$, "range", tab$, .from, tab$, .to
    for .n to 5
        .mean = Get mean: .n, .from, .to, "hertz"
        .median = Get quantile: .n, .from, .to, "hertz", 0.5
        .sd = Get standard deviation: .n, .from, .to, "hertz"
        .bandwidth = Get quantile of bandwidth: .n, .from, .to, "hertz", 0.5
        appendFileLine: out$, "formant", tab$, .mean, tab$, .median, tab$, .sd, tab$, .bandwidth
    endfor
endproc

procedure at: .t
    appendFileLine: out$, "at", tab$, .t
    for .n to 5
        .frequency = Get value at time: .n, .t, "hertz", "Linear"
        .bandwidth = Get bandwidth at time: .n, .t, "hertz", "Linear"
        appendFileLine: out$, "formant", tab$, .frequency, tab$, .bandwidth
    endfor
endproc
