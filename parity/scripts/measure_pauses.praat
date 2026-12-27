# Pauses and speech as intervals.
form: "Measure pauses"
    sentence: "Audio", ""
    sentence: "Out", ""
endform

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""

    @silences: 100, 0, -25, 0.1, 0.1
    @silences: 75, 0.01, -35, 0.2, 0.05
    @silences: 200, 0, -12, 0.03, 0.02
    @silences: 60, 0.004, -40, 0.3, 0.3
    @silences: 100, 0, -25, 5, 0.1
    @ofIntensity: 100, 0, -25, 0.1, 0.05
    @ofIntensity: 150, 0.002, -15, 0.05, 0.08

    @speech: 0, 0.3, 0.1, 70, 6000, -10, -35, 0.1, 0.1
    @speech: 0, 0.3, 0.1, 70, 6000, -20, -35, 0.1, 0.1
    @speech: 0.005, 0.2, 0.05, 10, 4000, -8, -25, 0.05, 0.2
    @speech: 0.02, 0.5, 0.01, 300, 3000, -5, -60, 0.2, 0.05
    # Averages in the lowest band only, which Praat overwrites.
    @speech: 0.01, 0.25, 0.08, 20, 9000, -14, -45, 0.03, 0.03
    # Many thresholds, so that a small difference in the curves shows.
    for k to 12
        @silences: 100, 0.002, -4 * k - 0.37, 0.01, 0.01
        @speech: 0.004, 0.3, 0.1, 70, 6000, -2.3 * k, -60, 0.01, 0.01
        # Where the two kinds of intervals nearly end together.
        @speech: 0.004, 0.05 + 0.02 * k, 0.03, 70, 6000, -8, -3 * k, 0.01, 0.01
    endfor
    removeObject: sound
endfor

procedure silences: .floor, .step, .threshold, .silence, .sounding
    selectObject: sound
    appendFileLine: txt$, "silences", tab$, .floor, tab$, .step, tab$, .threshold, tab$, .silence, tab$, .sounding
    nocheck noprogress To TextGrid (silences): .floor, .step, .threshold, .silence, .sounding, "silent", "sounding"
    @write
endproc

procedure ofIntensity: .floor, .step, .threshold, .silence, .sounding
    selectObject: sound
    appendFileLine: txt$, "of intensity", tab$, .floor, tab$, .step, tab$, .threshold, tab$, .silence, tab$, .sounding
    .intensity = nocheck noprogress To Intensity: .floor, .step, "yes"
    if .intensity <> undefined
        nocheck To TextGrid (silences): .threshold, .silence, .sounding, "silent", "sounding"
    endif
    @write
    if .intensity <> undefined
        removeObject: .intensity
    endif
endproc

procedure speech: .step, .long, .short, .from, .to, .flatness, .threshold, .nonspeech, .speech
    selectObject: sound
    appendFileLine: txt$, "speech", tab$, .step, tab$, .long, tab$, .short, tab$, .from, tab$, .to, tab$, .flatness, tab$, .threshold, tab$, .nonspeech, tab$, .speech
    nocheck noprogress To TextGrid (speech activity, LTSF): .step, .long, .short, .from, .to, .flatness, .threshold, .nonspeech, .speech, "non-speech", "speech"
    @write
endproc

# The selected TextGrid, if there is one.
procedure write
    if numberOfSelected ("TextGrid") = 1
        .grid = selected ("TextGrid")
        .tiers = Get number of tiers
        for .tier to .tiers
            .n = Get number of intervals: .tier
            for .i to .n
                .text$ = Get label of interval: .tier, .i
                .start = Get start time of interval: .tier, .i
                .end = Get end time of interval: .tier, .i
                appendFileLine: txt$, "interval ", .text$, tab$, .tier, tab$, .start, tab$, .end
            endfor
        endfor
        removeObject: .grid
    else
        appendFileLine: txt$, "refused"
    endif
endproc
