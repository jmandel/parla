# The other formant methods for several settings. Lines: a keyword, then tab-separated numbers. "analysis" gives the
# method (1 = keep all, 2 = sl, 3 = robust), the number of the setting, the settings, and the frame axis; "frame" the
# intensity (0 for "keep all", where it is that of Burg's method), then frequency and bandwidth per formant.
form: "Measure formant methods"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include formant_methods.praat
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for method to size (methods$#)
        for setting to size (steps#)
            selectObject: sound
            @analyse: methods$# [method], setting
            formant = selected ("Formant")
            n = Get number of frames
            x1 = Get time from frame number: 1
            dx = Get time step
            line$ = "analysis" + tab$ + string$ (method)
            line$ = line$ + tab$ + string$ (steps# [setting]) + tab$ + string$ (formants# [setting])
            line$ = line$ + tab$ + string$ (ceilings# [setting]) + tab$ + string$ (windows# [setting])
            line$ = line$ + tab$ + string$ (emphases# [setting]) + tab$ + string$ (deviations# [setting])
            line$ = line$ + tab$ + string$ (iterations# [setting]) + tab$ + string$ (tolerances# [setting])
            appendFileLine: out$, line$, tab$, n, tab$, string$ (dx), tab$, string$ (x1)
            @listFrames
            removeObject: formant
        endfor
    endfor
    removeObject: sound
endfor

procedure listFrames
    if method = 1
        # Praat cannot put these in a table: it does not expect more than one formant for every two poles.
        most = 2 * formants# [setting]
        for k to most
            selectObject: formant
            matrices [k] = To Matrix: k
        endfor
        for i to n
            selectObject: formant
            count = Get number of formants: i
            time = Get time from frame number: i
            line$ = "frame" + tab$ + "0"
            for k to count
                b = Get bandwidth at time: k, time, "hertz", "linear"
                line$ = line$ + tab$ + string$ (object [matrices [k], 1, i]) + tab$ + string$ (b)
            endfor
            appendFileLine: out$, line$
        endfor
        for k to most
            removeObject: matrices [k]
        endfor
    else
        table = Down to Table: "no", "no", 1, "yes", 17, "yes", 9, "yes"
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
    endif
endproc
