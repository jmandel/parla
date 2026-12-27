# Linear prediction with all methods. Lines: a keyword, then tab-separated numbers. "analysis" gives the method (from 1)
# and the settings of lpc_settings.praat, the number of frames, time step and time of the first frame, and the sampling
# period; "frame" the gain, then the coefficients; "formants" the frequencies and bandwidths of all frames with "To
# Formant", "all" those with "To Formant (keep all)".
form: "Measure LPC"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include lpc_settings.praat
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    original = Read from file: audio$ + "/" + files$# [file]
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (orders#)
        selectObject: original
        @prepare: setting
        sound = selected ("Sound")
        for method to size (methods$#)
            selectObject: sound
            @analyse: method, setting
            lpc = selected ("LPC")
            n = Get number of frames
            x1 = Get time from frame number: 1
            dx = Get time step
            period = Get sampling interval
            line$ = "analysis" + tab$ + string$ (method) + tab$ + string$ (orders# [setting])
            line$ = line$ + tab$ + string$ (rates# [setting]) + tab$ + string$ (windows# [setting])
            line$ = line$ + tab$ + string$ (steps# [setting]) + tab$ + string$ (emphases# [setting])
            line$ = line$ + tab$ + string$ (tolerances1# [setting]) + tab$ + string$ (tolerances2# [setting])
            line$ = line$ + tab$ + string$ (deviations# [setting]) + tab$ + string$ (iterations# [setting])
            line$ = line$ + tab$ + string$ (tolerances# [setting])
            line$ = line$ + tab$ + string$ (n) + tab$ + string$ (dx) + tab$ + string$ (x1) + tab$ + string$ (period)
            appendFileLine: out$, line$
            for i to n
                gain = Get gain in frame: i
                line$ = "frame" + tab$ + string$ (gain)
                a# = Get coefficients in frame: i
                for k to size (a#)
                    line$ = line$ + tab$ + string$ (a# [k])
                endfor
                appendFileLine: out$, line$
            endfor
            @formants: "formants", "To Formant", (orders# [setting] + 1) div 2
            @formants: "all", "To Formant (keep all)", orders# [setting]
            removeObject: lpc
        endfor
        removeObject: sound
    endfor
    removeObject: original
endfor

# For each frame, up to the number of formants that a table has room for: frequencies and bandwidths.
procedure formants: .key$, .command$, .most
    selectObject: lpc
    .formant = noprogress '.command$'
    .table = Down to Table: "no", "no", 1, "no", 1, "yes", 11, "yes"
    .line$ = .key$
    for .i to n
        .count = Get value: .i, "nformants"
        .line$ = .line$ + tab$ + string$ (.count)
        for .k to .count
            .f$ = Get value: .i, "F" + string$ (.k) + "(Hz)"
            .b$ = Get value: .i, "B" + string$ (.k) + "(Hz)"
            .line$ = .line$ + tab$ + .f$ + tab$ + .b$
        endfor
    endfor
    appendFileLine: out$, .line$
    removeObject: .table, .formant
endproc
