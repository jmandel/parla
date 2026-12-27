# Highest peak of made-up cepstra in which peaks are equally high, or lie at an edge of the range searched.
# Each line: the 24 values in dB, and the height and quefrency of the peak between 0.2 and 2 s.
form: "Measure cepstral peaks"
    sentence: "Audio", ""
    sentence: "Out", ""
endform

out$ = out$ + "/peaks.txt"
writeFile: out$, ""
random_initializeWithSeedUnsafelyButPredictably (1)
@peak: { 0, 1, 2, 3, 4, 5, 6, 9, 9, 6, 5, 4, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 0, 0 }
@peak: { 0, 1, 2, 3, 4, 5, 9, 9, 9, 6, 5, 4, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 0, 0 }
@peak: { 0, 1, 2, 3, 4, 9, 6, 5, 6, 9, 4, 4, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 0, 0 }
@peak: { 0, 1, 2, 3, 4, 9, 6, 5, 4, 3, 4, 6, 9, 4, 1, 0, 1, 2, 3, 2, 1, 0, 0, 0 }
@peak: { 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 }
@peak: { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7 }
@peak: { 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5 }
# Few different values, so that ties are common.
for i to 200
    x# = randomInteger# (24, 0, if i <= 100 then 3 else 9 fi)
    @peak: x#
endfor

procedure peak: .db#
    .matrix = Create simple Matrix: "x", 1, 24, "0"
    Formula: ~ 10 ^ (peak.db# [col] / 10)
    .file$ = out$ + ".tmp"
    # A PowerCepstrum starts at a quefrency of 0; steps of 0.1 s.
    writeFileLine: .file$, "File type = ""ooTextFile""", newline$, "Object class = ""PowerCepstrum 2""", newline$
    appendFileLine: .file$, 0, newline$, 2.3, newline$, 24, newline$, 0.1, newline$, 0, newline$, 1, newline$, 1, newline$, 1, newline$, 1, newline$, 1
    for .i to 24
        .z = object [.matrix, 1, .i]
        appendFileLine: .file$, .z
    endfor
    .cepstrum = Read from file: .file$
    deleteFile: .file$
    .height = Get peak: 0.5, 5, "parabolic"
    .quefrency = Get quefrency of peak: 0.5, 5, "parabolic"
    appendFile: out$, "peak"
    for .i to 24
        appendFile: out$, tab$, .db# [.i]
    endfor
    appendFileLine: out$, tab$, .height, tab$, .quefrency
    removeObject: .matrix, .cepstrum
endproc
