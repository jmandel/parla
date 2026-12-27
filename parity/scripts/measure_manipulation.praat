# Overlap-add resynthesis with changed pitch and duration, and simplified pitch contours.
# Of each resulting sound: size, duration, sums over 40 blocks, and about 100 samples.
form: "Measure manipulation"
    sentence: "Audio", ""
    sentence: "Out", ""
endform

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    @measure: "standard", 0.01, 75, 600
    @measure: "low", 0.02, 50, 300
    @measure: "high", 0.005, 100, 700
    removeObject: sound
endfor

procedure measure: .set$, .step, .floor, .ceiling
    base$ = out$ + "/" + name$ + "." + .set$
    txt$ = base$ + ".txt"
    writeFileLine: txt$, "settings", tab$, .step, tab$, .floor, tab$, .ceiling
    selectObject: sound
    .d = Get total duration
    manipulation = noprogress To Manipulation: .step, .floor, .ceiling
    .pulses = Extract pulses
    Save as short text file: base$ + ".PointProcess"
    selectObject: manipulation
    tier = Extract pitch tier
    Save as short text file: base$ + ".PitchTier"
    @stylise: 0.5
    @stylise: 2
    @stylise: 6

    # Without duration points.
    @resynthesis: "same"
    @scaled: 1.5
    @resynthesis: "raised"
    @scaled: 0.6
    @resynthesis: "lowered"
    contour = Create PitchTier: "contour", 0, .d
    Add point: 0.1 * .d, 120
    Add point: 0.45 * .d, 310
    Add point: 0.5 * .d, 90
    Add point: 0.9 * .d, 200
    selectObject: manipulation, contour
    Replace pitch tier
    @resynthesis: "contour"

    # With duration points.
    @durations: 0.5, 1, 0.5, 1
    @resynthesis: "contour_unchanged_duration"
    selectObject: manipulation, tier
    Replace pitch tier
    @durations: 0.5, 1.7, 0.5, 1.7
    @resynthesis: "stretched"
    @durations: 0.5, 0.55, 0.5, 0.55
    @resynthesis: "compressed"
    @scaled: 1.2
    @durations: 0.2, 0.7, 0.6, 2.4
    @resynthesis: "varying"
    removeObject: manipulation, .pulses, tier, contour
endproc

procedure stylise: .resolution
    selectObject: tier
    .copy = Copy: "stylised"
    Stylize: .resolution, "semitones"
    Save as short text file: base$ + ".stylised" + string$ (.resolution) + ".PitchTier"
    removeObject: .copy
endproc

procedure scaled: .factor
    selectObject: tier
    .copy = Copy: "scaled"
    Multiply frequencies: 0, 1000, .factor
    selectObject: manipulation, .copy
    Replace pitch tier
    removeObject: .copy
endproc

procedure durations: .t1, .v1, .t2, .v2
    .tier = Create DurationTier: "duration", 0, measure.d
    Add point: .t1 * measure.d, .v1
    if .t2 <> .t1
        Add point: .t2 * measure.d, .v2
    endif
    selectObject: manipulation, .tier
    Replace duration tier
    removeObject: .tier
    appendFileLine: txt$, "duration", tab$, .t1, tab$, .v1, tab$, .t2, tab$, .v2
endproc

procedure resynthesis: .label$
    # Voiceless stretches are copied in pieces of random length if there are duration points.
    random_initializeWithSeedUnsafelyButPredictably (1)
    selectObject: manipulation
    .sound = Get resynthesis (overlap-add)
    .n = Get number of samples
    .channels = Get number of channels
    .xmax = Get end time
    .matrix = Down to Matrix
    .x# = Get all values in row: 1
    removeObject: .sound, .matrix
    appendFileLine: txt$, "result ", .label$, tab$, .channels, tab$, .n, tab$, .xmax
    .block = ceiling (.n / 40)
    .from = 1
    while .from <= .n
        .to = min (.n, .from + .block - 1)
        .part# = part# (.x#, .from, .to)
        appendFileLine: txt$, "block", tab$, .from - 1, tab$, .to, tab$, sum (.part#), tab$, sumOver (i to size (.part#), .part# [i] ^ 2)
        .from = .to + 1
    endwhile
    .step = max (1, floor (.n / 100))
    .i = 1 + floor (.step / 3)
    while .i <= .n
        appendFileLine: txt$, "sample", tab$, .i - 1, tab$, .x# [.i]
        .i = .i + .step
    endwhile
endproc
