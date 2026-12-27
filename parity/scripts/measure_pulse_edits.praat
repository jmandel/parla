# Pulses that a person changed: points added and removed, and jitter, shimmer and the counts of the voice report after it.
# Lines: a keyword, then tab-separated numbers. "do" gives the number of what was done; "times" the pulses; "report" for
# the whole recording and a part: the range, the number of pulses, of periods and of voice breaks, mean and standard
# deviation of the period, five measures of jitter and six of shimmer.
form: "Measure pulse edits"
    sentence: "Audio", ""
    sentence: "Output", ""
endform

procedure report: .t1, .t2
    selectObject: sound, pitch, pulses
    .r$ = Voice report: .t1, .t2, 75, 600, 1.3, 1.6, 0.03, 0.45
    .line$ = "report" + tab$ + string$ (.t1) + tab$ + string$ (.t2)
    .line$ = .line$ + tab$ + string$ (extractNumber (.r$, "Number of pulses: "))
    .line$ = .line$ + tab$ + string$ (extractNumber (.r$, "Number of periods: "))
    .line$ = .line$ + tab$ + string$ (extractNumber (.r$, "Number of voice breaks: "))
    selectObject: pulses
    .shortest = 0.8 / 600
    .longest = 1.25 / 75
    .v# = zero# (13)
    .v# [1] = Get mean period: .t1, .t2, .shortest, .longest, 1.3
    .v# [2] = Get stdev period: .t1, .t2, .shortest, .longest, 1.3
    .v# [3] = Get jitter (local): .t1, .t2, .shortest, .longest, 1.3
    .v# [4] = Get jitter (local, absolute): .t1, .t2, .shortest, .longest, 1.3
    .v# [5] = Get jitter (rap): .t1, .t2, .shortest, .longest, 1.3
    .v# [6] = Get jitter (ppq5): .t1, .t2, .shortest, .longest, 1.3
    .v# [7] = Get jitter (ddp): .t1, .t2, .shortest, .longest, 1.3
    selectObject: sound, pulses
    .v# [8] = Get shimmer (local): .t1, .t2, .shortest, .longest, 1.3, 1.6
    .v# [9] = Get shimmer (local_dB): .t1, .t2, .shortest, .longest, 1.3, 1.6
    .v# [10] = Get shimmer (apq3): .t1, .t2, .shortest, .longest, 1.3, 1.6
    .v# [11] = Get shimmer (apq5): .t1, .t2, .shortest, .longest, 1.3, 1.6
    .v# [12] = Get shimmer (apq11): .t1, .t2, .shortest, .longest, 1.3, 1.6
    .v# [13] = Get shimmer (dda): .t1, .t2, .shortest, .longest, 1.3, 1.6
    for .i to 13
        .line$ = .line$ + tab$ + string$ (.v# [.i])
    endfor
    appendFileLine: out$, .line$
endproc

procedure measure: .number
    appendFileLine: out$, "do", tab$, .number
    selectObject: pulses
    .n = Get number of points
    .line$ = "times"
    for .i to .n
        .t = Get time from index: .i
        .line$ = .line$ + tab$ + string$ (.t)
    endfor
    appendFileLine: out$, .line$
    @report: 0, duration
    @report: 0.3 * duration, 0.7 * duration
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    pitch = noprogress To Pitch (raw cross-correlation): 0, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
    selectObject: sound, pitch
    pulses = noprogress To PointProcess (cc)
    @measure: 0
    selectObject: pulses
    Remove points between: 0.4 * duration, 0.45 * duration
    @measure: 1
    selectObject: pulses
    Remove point near: 0.55 * duration
    Remove point near: 0.55 * duration
    Remove point near: 0
    @measure: 2
    selectObject: pulses
    Add point: 0.42 * duration
    Add point: 0.55 * duration
    Add point: 0.42 * duration + 0.008
    Add point: 0.9999 * duration
    @measure: 3
    selectObject: pulses
    Remove points between: 0.41 * duration, 0.42 * duration
    Remove point near: 0.55 * duration
    @measure: 4
    removeObject: sound, pitch, pulses
endfor
