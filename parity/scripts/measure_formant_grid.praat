# Formants as points that can be moved, and sounds filtered with them.
form: "Measure formant grid"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include write_sound.praat

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    d = Get total duration
    rate = Get sampling frequency
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    pulses = noprogress To PointProcess (periodic, cc): 75, 600
    Save as short text file: out$ + "/" + name$ + ".PointProcess"
    source = To Sound (pulse train): 44100, 0.7, 0.05, 30

    # Five formants every 12.5 ms, and three every 30 ms.
    @measured: "five", 0.0125, 5, 5500, 0.025
    @measured: "three", 0.03, 3, 3000, 0.03

    @created: "schwa", 10, 550, 1100, 60, 50
    @created: "narrow", 4, 400, 900, 30, 20
    # The first lies at half the sampling frequency.
    @created: "edge", 2, rate / 2, 1000, 200, 100

    @oneFormant: 1000, 100
    @oneFormant: 500, 50
    @oneFormant: 3000, 400
    @oneFormant: 0, 30
    selectObject: sound
    Copy: "inplace"
    Filter with one formant (in-place): 1500, 80
    @writeSound: "one formant 1500 80"
    removeObject: sound, pulses, source
endfor

procedure measured: .set$, .step, .n, .ceiling, .window
    selectObject: sound
    .d = Get total duration
    if .d >= 2 * .window
        .formant = noprogress To Formant (burg): .step, .n, .ceiling, .window, 50
        Save as short text file: out$ + "/" + name$ + "." + .set$ + ".Formant"
        grid = Down to FormantGrid
        @filters: .set$
        # F1 100 Hz higher, F2 a tenth lower.
        selectObject: grid
        Formula (frequencies): "if row = 1 then self + 100 else if row = 2 then self * 0.9 else self fi fi"
        @filters: .set$ + " moved"
        # Between 0.3 and 0.6 of the duration F2 moves in a line, with one bandwidth.
        selectObject: grid
        Remove formant points between: 2, 0.3 * d, 0.6 * d
        Add formant point: 2, 0.35 * d, 900
        Add formant point: 2, 0.55 * d, 2100
        Remove bandwidth points between: 2, 0.3 * d, 0.6 * d
        Add bandwidth point: 2, 0.45 * d, 90
        @filters: .set$ + " edited"
        removeObject: .formant, grid
    endif
endproc

procedure created: .label$, .n, .f, .fspacing, .b, .bspacing
    grid = Create FormantGrid: "grid", 0, d, .n, .f, .fspacing, .b, .bspacing
    @filters: .label$
    removeObject: grid
endproc

procedure filters: .label$
    selectObject: source, grid
    Filter
    @writeSound: "source " + .label$
    selectObject: source, grid
    Filter (no scale)
    @writeSound: "unscaled " + .label$
    selectObject: sound, grid
    Filter
    @writeSound: "recording " + .label$
    selectObject: grid
    @values: .label$, 0.05, 0.1
    selectObject: grid
    @values: .label$, 0.0125, 0.3
endproc

procedure values: .label$, .step, .intensity
    .formant = To Formant: .step, .intensity
    .frames = Get number of frames
    .t1 = Get time from frame number: 1
    appendFileLine: txt$, "formant ", .label$, tab$, .step, tab$, .intensity, tab$, .frames, tab$, .t1
    .every = max (1, floor (.frames / 12))
    .i = 1
    while .i <= .frames
        .n = Get number of formants: .i
        .t = Get time from frame number: .i
        .line$ = ""
        for .f to .n
            .frequency = Get value at time: .f, .t, "hertz", "linear"
            .bandwidth = Get bandwidth at time: .f, .t, "hertz", "linear"
            .line$ = .line$ + tab$ + string$ (.frequency) + tab$ + string$ (.bandwidth)
        endfor
        appendFileLine: txt$, "frame", tab$, .i - 1, .line$
        .i = .i + .every
    endwhile
    removeObject: .formant
endproc

procedure oneFormant: .frequency, .bandwidth
    selectObject: sound
    Filter (one formant): .frequency, .bandwidth
    @writeSound: "one formant " + string$ (.frequency) + " " + string$ (.bandwidth)
endproc
