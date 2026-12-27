# Harmonics-to-noise ratio of every recording, by cross-correlation and autocorrelation, each with
# standard settings and two others. Lines: "analysis" method (0 cc, 1 ac) step floor silence periods;
# "refused" if Praat gave an error; "axis" nx dx x1; "db" one value per frame (-200 = silent);
# "mean" from to value.
form: "Measure harmonicity"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/harmonicity"
endform

procedure analyse: .method, .step, .floor, .silence, .periods
    selectObject: sound
    appendFileLine: out$, "analysis", tab$, .method, tab$, .step, tab$, .floor, tab$, .silence, tab$, .periods
    if .method = 0
        nocheck To Harmonicity (cc): .step, .floor, .silence, .periods
    else
        nocheck To Harmonicity (ac): .step, .floor, .silence, .periods
    endif
    if numberOfSelected ("Harmonicity") = 0
        appendFileLine: out$, "refused"
    else
        .harmonicity = selected ("Harmonicity")
        .nx = Get number of frames
        .dx = Get time step
        .x1 = Get time from frame number: 1
        .end = Get end time
        appendFileLine: out$, "axis", tab$, .nx, tab$, .dx, tab$, .x1
        for .i to .nx
            .value = Get value in frame: .i
            appendFileLine: out$, "db", tab$, .value
        endfor
        .mean = Get mean: 0, 0
        appendFileLine: out$, "mean", tab$, 0, tab$, 0, tab$, .mean
        for .i to 10
            .from = .i / 13 * .end
            .to = .from + .i / 40 * .end
            .mean = Get mean: .from, .to
            appendFileLine: out$, "mean", tab$, .from, tab$, .to, tab$, .mean
            # From one frame centre to another.
            .from = .x1 + floor (.i / 13 * .nx) * .dx
            .to = .from + 3 * .dx
            .mean = Get mean: .from, .to
            appendFileLine: out$, "mean", tab$, .from, tab$, .to, tab$, .mean
        endfor
        removeObject: .harmonicity
    endif
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [ifile]
    out$ = output$ + "/" + files$# [ifile] - ".wav" + ".txt"
    writeFile: out$, ""
    @analyse: 0, 0.01, 75, 0.1, 1.0
    @analyse: 0, 0.0073, 120, 0.03, 2.5
    @analyse: 0, 0.02, 50, 0.0, 1.2
    @analyse: 1, 0.01, 75, 0.1, 4.5
    @analyse: 1, 0.0073, 120, 0.03, 3.0
    @analyse: 1, 0.02, 100, 0.0, 6.0
    removeObject: sound
endfor
