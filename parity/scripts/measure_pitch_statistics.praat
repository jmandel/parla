# Pitch statistics in four units over many time ranges, and values at many times.
# Lines: "ac" or "cc" (filtered autocorrelation or raw cross-correlation, standard settings), then
# "range" from to unit mean sd q10 q50 q90 minimum maximum, "value" time unit nearest linear.
# Units: 0 Hz, 1 mel, 2 semitones re 100 Hz, 3 ERB.
form: "Measure pitch statistics"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/pitch_statistics"
endform
unit$# = { "Hertz", "mel", "semitones re 100 Hz", "ERB" }
unitOfSd$# = { "Hertz", "mel", "semitones", "ERB" }

procedure range: .from, .to
    for .unit to 4
        .mean = Get mean: .from, .to, unit$# [.unit]
        .sd = Get standard deviation: .from, .to, unitOfSd$# [.unit]
        .q10 = Get quantile: .from, .to, 0.1, unit$# [.unit]
        .q50 = Get quantile: .from, .to, 0.5, unit$# [.unit]
        .q90 = Get quantile: .from, .to, 0.9, unit$# [.unit]
        .min = Get minimum: .from, .to, unit$# [.unit], "parabolic"
        .max = Get maximum: .from, .to, unit$# [.unit], "parabolic"
        appendFileLine: out$, "range", tab$, .from, tab$, .to, tab$, .unit - 1, tab$, .mean, tab$, .sd, tab$, .q10, tab$, .q50, tab$, .q90, tab$, .min, tab$, .max
    endfor
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [ifile]
    out$ = output$ + "/" + files$# [ifile] - ".wav" + ".txt"
    writeFile: out$, ""
    for method to 2
        selectObject: sound
        if method = 1
            pitch = To Pitch (filtered autocorrelation): 0, 50, 800, 15, "no", 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
            appendFileLine: out$, "ac"
        else
            pitch = To Pitch (raw cross-correlation): 0, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
            appendFileLine: out$, "cc"
        endif
        end = Get end time
        nx = Get number of frames
        dx = Get time step
        x1 = Get time from frame number: 1
        @range: 0, 0
        @range: -1, end + 1
        @range: end + 1, end + 2
        # Edges at, just beside and halfway between frame centres; short ranges, some without any centre.
        for i to 12
            frame = floor (i / 13 * nx)
            t = x1 + frame * dx
            @range: t, t + 5 * dx
            @range: t + 0.5 * dx, t + 8.5 * dx
            @range: t + 0.2 * dx, t + 0.9 * dx
            @range: t - 0.7 * dx, t + 12.3 * dx
            @range: 0, t
        endfor
        for i from 0 to 120
            # Every fourth time lies at a frame centre or halfway between two.
            t = if i mod 4 = 0 then x1 + (floor (i / 120 * nx) + (i mod 8) / 8) * dx else i / 120 * end fi
            for unit to 4
                if unit = 1 or i mod 10 = 0
                    nearest = Get value at time: t, unit$# [unit], "nearest"
                    linear = Get value at time: t, unit$# [unit], "linear"
                    appendFileLine: out$, "value", tab$, t, tab$, unit - 1, tab$, nearest, tab$, linear
                endif
            endfor
        endfor
        removeObject: pitch
    endfor
    removeObject: sound
endfor
