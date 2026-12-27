# Power cepstrograms, and the cepstral peak prominence with several kinds of smoothing and trend line.
#
# Of a cepstrogram: its axes, the sum of all values and one value in 1009 or so; of the peaks: every 10th frame.
form: "Measure cepstrum"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include cepstrum_settings.praat

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    for set to size (floors#)
        @measure: cepstrumSets$# [set], floors# [set], cepstrumSteps# [set], maxima# [set], emphases# [set]
    endfor
    removeObject: sound
endfor

procedure measure: .set$, .floor, .step, .maximum, .emphasis
    txt$ = out$ + "/" + name$ + "." + .set$ + ".txt"
    writeFileLine: txt$, "settings", tab$, .floor, tab$, .step, tab$, .maximum, tab$, .emphasis
    selectObject: sound
    .duration = Get total duration
    if .duration < 6 / .floor
        appendFileLine: txt$, "too_short"
    else
        cepstrogram = noprogress To PowerCepstrogram: .floor, .step, .maximum, .emphasis
        @cepstrogram
        @cases: .set$
        removeObject: cepstrogram
    endif
endproc

procedure cepstrogram
    selectObject: cepstrogram
    .nx = Get number of frames
    .x1 = Get time from frame number: 1
    .m = To Matrix
    .ny = Get number of rows
    .dy = Get row distance
    .ymax = Get highest y
    .sum = Get sum
    appendFileLine: txt$, "axes", tab$, .nx, tab$, .x1, tab$, .ny, tab$, .dy, tab$, .ymax, tab$, .sum
    @stride: .nx * .ny
    .i = 0
    while .i < .nx * .ny
        .frame = .i div .ny
        .bin = .i mod .ny
        appendFileLine: txt$, "value", tab$, .frame, tab$, .bin, tab$, object [.m, .bin + 1, .frame + 1]
        .i = .i + stride.stride
    endwhile
    removeObject: .m
endproc

procedure case: .subtract$, .seconds, .quefrency, .low, .high, .from, .to, .trend$, .fit$
    @prominence: .subtract$, .seconds, .quefrency, .low, .high, .from, .to, .trend$, .fit$
    appendFileLine: txt$, "cpps", tab$, if .subtract$ = "yes" then 1 else 0 fi, tab$, .seconds, tab$, .quefrency, tab$, .low, tab$, .high, tab$, .from, tab$, .to,
    ... tab$, if .trend$ = "Straight" then 1 else 0 fi, tab$, if .fit$ = "Robust slow" then 1 else 0 fi, tab$, prominence.cpps
    selectObject: prominence.table
    .rows = Get number of rows
    .row = 1
    while .row <= .rows
        appendFile: txt$, "peak", tab$, .row - 1
        for .column to 6
            .label$ = Get column label: .column
            .value = Get value: .row, .label$
            appendFile: txt$, tab$, .value
        endfor
        appendFile: txt$, newline$
        .row = .row + 10
    endwhile
    removeObject: prominence.flat, prominence.smooth, prominence.table
endproc
