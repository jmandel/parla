# Means, covariances and ellipses for each vowel of the published tables, and formants of intervals.
# Lines of <table>.<scale>.txt: vowel, count, mean F2, mean F1, covariance (F2 F2, F2 F1, F1 F1), area of the ellipses of 1
# and 2.5 sigmas and of 95% and 50% confidence, and the first eigenvector (F2, F1).
# Lines of <recording>.txt: start, end, medians of F1 to F4 over the middle half, values of F1 to F4 at the middle.
form: "Measure vowels"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/vowels"
endform

@table: "peterson-barney-1952", "Create formant table (Peterson & Barney 1952)", "hertz bark mel erb logarithmic"
@table: "weenink-1985", "Create formant table (Weenink 1985)", "bark logarithmic"

recordings$# = { "sentence_male", "sentence_female", "voice_creaky" }
for r to size (recordings$#)
    out$ = output$ + "/" + recordings$# [r] + ".txt"
    writeFile: out$, ""
    sound = Read from file: audio$ + "/" + recordings$# [r] + ".wav"
    duration = Get total duration
    formant = noprogress To Formant (burg): 0, 5, 5500, 0.025, 50
    for i to 24
        start = duration * i / 26.3
        end = start + 0.03 + 0.017 * i
        end = min (end, duration)
        appendFile: out$, start, tab$, end
        for f to 4
            v = Get quantile: f, start + 0.25 * (end - start), end - 0.25 * (end - start), "hertz", 0.5
            appendFile: out$, tab$, v
        endfor
        for f to 4
            v = Get value at time: f, 0.5 * (start + end), "hertz", "Linear"
            appendFile: out$, tab$, v
        endfor
        appendFileLine: out$, ""
    endfor
    removeObject: sound, formant
endfor

procedure table: .name$, .command$, .scales$
    .scales$# = splitByWhitespace$# (.scales$)
    for .s to size (.scales$#)
        .scale$ = .scales$# [.s]
        .out$ = output$ + "/" + .name$ + "." + .scale$ + ".txt"
        writeFile: .out$, ""
        .table = do (.command$)
        for .c to 2
            .column$ = if .c = 1 then "F1" else "F2" fi
            if .scale$ = "bark"
                Formula: .column$, "hertzToBark (self)"
            elsif .scale$ = "mel"
                Formula: .column$, "hertzToMel (self)"
            elsif .scale$ = "erb"
                Formula: .column$, "hertzToErb (self)"
            elsif .scale$ = "logarithmic"
                Formula: .column$, "log10 (self)"
            endif
        endfor
        .names = Collapse rows: "Vowel", "", "F1", "", "", ""
        .n = Get number of rows
        for .v to .n
            selectObject: .names
            .vowel$ = Get value: .v, "Vowel"
            @vowel: .vowel$
        endfor
        removeObject: .table, .names
    endfor
endproc

procedure vowel: .vowel$
    selectObject: table.table
    .rows = Extract rows where column (text): "Vowel", "is equal to", .vowel$
    .n = Get number of rows
    .data = Create TableOfReal: "data", .n, 2
    for .i to .n
        Set value: .i, 1, object [.rows, .i, "F2"]
        Set value: .i, 2, object [.rows, .i, "F1"]
    endfor
    .sscp = To SSCP: 0, 0, 0, 0
    .x = Get centroid element: 1
    .y = Get centroid element: 2
    .area1 = Get sigma ellipse area: 1, 1, 2
    .area2 = Get sigma ellipse area: 2.5, 1, 2
    .area3 = Get confidence ellipse area: 0.95, 1, 2
    .area4 = Get confidence ellipse area: 0.5, 1, 2
    .covariance = To Covariance: 1
    .xx = Get value: 1, 1
    .xy = Get value: 1, 2
    .yy = Get value: 2, 2
    .pca = To PCA
    .ex = Get eigenvector element: 1, 1
    .ey = Get eigenvector element: 1, 2
    appendFileLine: table.out$, .vowel$, tab$, .n, tab$, .x, tab$, .y, tab$, .xx, tab$, .xy, tab$, .yy,
    ... tab$, .area1, tab$, .area2, tab$, .area3, tab$, .area4, tab$, .ex, tab$, .ey
    removeObject: .rows, .data, .sscp, .covariance, .pca
endproc
