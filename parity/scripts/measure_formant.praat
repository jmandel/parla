# Formants (Burg) for several settings. Lines: a keyword, then tab-separated numbers. "setting" gives the settings and
# the frame axis; "frame" the intensity, then frequency and bandwidth per formant.
form: "Measure formants"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
include formant_settings.praat
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    rate = Get sampling frequency
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (steps#)
        ceiling = ceilings# [setting]
        if ceiling = -1
            ceiling = rate
        endif
        selectObject: sound
        formant = noprogress To Formant (burg): steps# [setting], formants# [setting], ceiling, windows# [setting], emphases# [setting]
        n = Get number of frames
        x1 = Get time from frame number: 1
        dx = Get time step
        most = Get maximum number of formants
        fewest = Get minimum number of formants
        appendFileLine: out$, "setting", tab$, steps# [setting], tab$, formants# [setting], tab$, string$ (ceiling), tab$, windows# [setting], tab$, emphases# [setting], tab$, n, tab$, string$ (dx), tab$, string$ (x1)
        table = Down to Table: "no", "no", 1, "yes", 17, "yes", 11, "yes"
        for i to n
            count = Get value: i, "nformants"
            intensity$ = Get value: i, "intensity"
            line$ = "frame" + tab$ + intensity$
            for k to count
                f$ = Get value: i, "F" + string$ (k) + "(Hz)"
                b$ = Get value: i, "B" + string$ (k) + "(Hz)"
                line$ = line$ + tab$ + f$ + tab$ + b$
            endfor
            appendFileLine: out$, line$
        endfor
        removeObject: table

        # Queries: whole recording, part, a range between two frames, just beyond an end; and values at several times.
        selectObject: formant
        froms# = { 0, 0.31 * duration, 0.503 * duration, 0 }
        tos# = { 0, 0.72 * duration, 0.504 * duration, 0.02 }
        for k to 5
            for range to size (froms#)
                a = Get mean: k, froms# [range], tos# [range], "hertz"
                b = Get standard deviation: k, froms# [range], tos# [range], "hertz"
                c = Get quantile: k, froms# [range], tos# [range], "hertz", 0.5
                d = Get quantile: k, froms# [range], tos# [range], "hertz", 0.9
                appendFileLine: out$, "range", tab$, k, tab$, string$ (froms# [range]), tab$, string$ (tos# [range]), tab$, string$ (a), tab$, string$ (b), tab$, string$ (c), tab$, string$ (d)
            endfor
            for t from 0 to 13
                time = duration * t / 13
                a = Get value at time: k, time, "hertz", "linear"
                b = Get bandwidth at time: k, time, "hertz", "linear"
                appendFileLine: out$, "time", tab$, k, tab$, string$ (time), tab$, string$ (a), tab$, string$ (b)
            endfor
        endfor

        for tracks from 2 to min (fewest, 4)
            tracked = Track: tracks, 550, 1650, 2750, 3850, 4950, 1, 1, 1
            table = Down to Table: "no", "no", 1, "no", 1, "no", 7, "no"
            line$ = "track" + tab$ + string$ (tracks)
            for i to n
                for k to tracks
                    f$ = Get value: i, "F" + string$ (k) + "(Hz)"
                    line$ = line$ + tab$ + f$
                endfor
            endfor
            appendFileLine: out$, line$
            removeObject: table, tracked
            selectObject: formant
        endfor
        removeObject: formant
    endfor
    removeObject: sound
endfor
