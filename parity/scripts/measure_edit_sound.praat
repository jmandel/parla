# Steps on the sound. Commands of the Sound editor do not run without a window, so cut and paste are done here on the samples
# that foned/SoundArea.cpp chooses. For a filter on a stretch: Extract part, the filter, and the result in place of the part.
# Lines: "times": the four times of a set, "crossing": channel (from 0), time, nearest zero crossing, "intensity": dB; "noise": a
# result of Reduce noise follows for each channel as if it were alone. And the lines of write_sound.praat.
form: "Measure editing"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include write_sound.praat
soundBlocks = 6
soundSamples = 20

# Rounded as in Sampled_getWindowSamples, which matters for the centres of samples.
procedure window: .a, .b
    first = max (1, 1 + ceiling ((.a - x1) / dx))
    last = min (nx, 1 + floor ((.b - x1) / dx))
endproc

procedure low: .t
    selectObject: s
    .x = Get sample number from time: .t
    .result = min (nx, max (0, floor (.x)))
endproc

# Samples up to left, those of a clip if it is not 0, and from right + 1 on.
procedure splice: .label$, .left, .clip, .right
    .added = 0
    if .clip
        selectObject: .clip
        .added = Get number of samples
    endif
    .n = .left + .added + nx - .right
    .new = Create Sound from formula: "x", ny, 0, .n * dx, 1 / dx, "0"
    .right -= .left + .added
    .last = .left + .added
    if .clip
        Formula: ~ if col <= .left then object [s, row, col] else if col <= .last then object [.clip, row, col - .left] else object [s, row, col + .right] fi fi
    else
        Formula: ~ if col <= .left then object [s, row, col] else object [s, row, col + .right] fi
    endif
    @writeSound: .label$
endproc

# The selected sound, which has the samples from first to last, in place of these.
procedure putBack: .label$
    .part = selected ("Sound")
    selectObject: s
    .copy = Copy: "copy"
    Formula: ~ if col >= first and col <= last then object [.part, row, col - first + 1] else self fi
    @writeSound: .label$
    removeObject: .part
endproc

# The selected sound, filtered in one way out of eleven.
procedure filter: .kind
    .in = selected ("Sound")
    .before = Get intensity (dB)
    if .kind = 1
        Filter (pass Hann band): 500, 1000, 100
    elsif .kind = 2
        Filter (pass Hann band): 0, 3000, 20
    elsif .kind = 3
        Filter (stop Hann band): 300, 0, 77
    elsif .kind = 4
        Filter (stop Hann band): 1000, 2000, 150
        nocheck Scale intensity: .before
    elsif .kind = 5
        Filter (one formant): 1000, 100
    elsif .kind = 6
        Filter (one formant): 300, 30
        nocheck Scale intensity: .before
    elsif .kind = 7
        Copy: "formant"
        .dx = Get sampling period
        .a1 = 2 * exp (-pi * 80 * .dx) * cos (2 * pi * 2000 * .dx)
        .a2 = exp (-2 * pi * 80 * .dx)
        Formula: ~ self + (if col > 1 then .a1 * self [col - 1] else 0 fi) - (if col > 2 then .a2 * self [col - 2] else 0 fi)
    elsif .kind = 8
        Filter (pre-emphasis): 50
    elsif .kind = 9
        Filter (pre-emphasis): 300
        nocheck Scale intensity: .before
    elsif .kind = 10
        Filter (de-emphasis): 50
    else
        Copy: "de-emphasis"
        .dx = Get sampling period
        .f = exp (-2 * pi * 200 * .dx)
        Formula: ~ if col > 1 then self + .f * self [col - 1] else self fi
    endif
    .out = selected ("Sound")
    removeObject: .in
    selectObject: .out
endproc

procedure noise: .kind
    if .kind = 1
        Reduce noise: 0, 0, 0.025, 80, 10000, 40, -20, "spectral-subtraction"
    elsif .kind = 2
        Reduce noise: 0.02 * duration, 0.02 * duration + 0.09, 0.0171, 0, 0, 40, -45, "spectral-subtraction"
    else
        Remove noise: 0, 0, 0.032, 100, 5000, 100, "spectral-subtraction"
    endif
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    s = Read from file: audio$ + "/" + files$# [file]
    nx = Get number of samples
    ny = Get number of channels
    dx = Get sampling period
    x1 = Get time from sample number: 1
    duration = Get total duration
    txt$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: txt$
    for set to 3
        # Between samples, at the centres of samples, and at the start and the end.
        if set = 1
            a = 0.3137 * duration
            b = 0.5219 * duration
            c = 0.613 * duration
            d = 0.748 * duration
        elsif set = 2
            selectObject: s
            a = Get time from sample number: round (0.2 * nx)
            b = Get time from sample number: round (0.6 * nx)
            c = Get time from sample number: round (0.1 * nx)
            d = Get time from sample number: round (0.3 * nx)
        else
            a = 0
            b = 0.25 * duration
            c = 0.87 * duration
            d = duration
        endif
        appendFileLine: txt$, "times", tab$, a, tab$, b, tab$, c, tab$, d
        @window: a, b
        @splice: "cut", first - 1, 0, last
        n = last - first + 1
        kept = Create Sound from formula: "keep", ny, 0, n * dx, 1 / dx, ~ object [s, row, col + first - 1]
        @writeSound: "keep"
        selectObject: s
        clip = Extract part: c, d, "rectangular", 1, "no"
        @low: a
        left = low.result
        @low: b
        right = low.result
        @splice: "paste before", left, clip, left
        @splice: "paste over", left, clip, right
        @splice: "paste after", right, clip, right

        selectObject: s
        Copy: "x"
        Set part to zero: a, b, "at exactly these times"
        @writeSound: "silence"
        selectObject: s
        # As the editor does. The command is only for a whole sound, and in an extracted part that begins at the centre of a
        # sample it can take that sample for one outside.
        Copy: "x"
        Formula: ~ if col >= first and col <= last then object [s, row, first + last - col] else self fi
        @writeSound: "reverse"
        selectObject: s
        Copy: "x"
        Fade in: 0, a, b - a, "no"
        @writeSound: "fade in"
        selectObject: s
        Copy: "x"
        Fade out: 0, a, b - a, "no"
        @writeSound: "fade out"
        selectObject: s
        Copy: "x"
        Formula (part): a, b, 1, ny, ~ self * 10 ^ (-7.5 / 20)
        @writeSound: "level"
        for kind to 11
            if (kind + set) mod 3 = 0 or set = 1
                selectObject: s
                Extract part: a, b, "rectangular", 1, "no"
                @filter: kind
                @putBack: "filter part " + string$ (kind)
            endif
        endfor
        overlap = min (0.01 * set ^ 2, 0.3 * (d - c), 0.4 * duration)
        # Praat joins them in the order of its list.
        selectObject: s
        one = Copy: "one"
        selectObject: clip
        two = Copy: "two"
        selectObject: one, two
        Concatenate
        @writeSound: "append"
        selectObject: one, two
        Concatenate with overlap: overlap
        @writeSound: "append overlap"
        selectObject: clip
        four = Copy: "four"
        selectObject: s
        five = Copy: "five"
        selectObject: four, five
        Concatenate
        @writeSound: "prepend"
        selectObject: four, five
        Concatenate with overlap: overlap
        @writeSound: "prepend overlap"
        selectObject: one, two
        Combine to stereo
        @writeSound: "add channels"
        selectObject: four, five
        Combine to stereo
        @writeSound: "add longer channels"
        removeObject: one, two, four, five, clip
    endfor

    for kind to 11
        selectObject: s
        Copy: "x"
        @filter: kind
        @writeSound: "filter " + string$ (kind)
    endfor
    selectObject: s
    Copy: "x"
    Multiply: -1.5
    @writeSound: "multiply"
    selectObject: s
    Copy: "x"
    Reverse
    @writeSound: "reverse all"
    selectObject: s
    Copy: "x"
    Scale peak: 0.5
    @writeSound: "scale peak"
    selectObject: s
    Copy: "x"
    nocheck Scale intensity: 63
    @writeSound: "scale intensity"
    selectObject: s
    Copy: "x"
    Subtract mean
    @writeSound: "subtract mean"
    selectObject: s
    Resample: 10000, 50
    @writeSound: "resample 1"
    selectObject: s
    Resample: 48000, 1
    @writeSound: "resample 2"
    selectObject: s
    Convert to mono
    @writeSound: "mono"
    selectObject: s
    Extract one channel: ny
    @writeSound: "channel"
    if duration > 0.2
        # Praat's result has the name of what it was made from and random stretches of noise; the seed is that of the port.
        selectObject: s
        mono = Convert to mono
        random_initializeWithSeedUnsafelyButPredictably (1)
        Lengthen (overlap-add): 75, 600, 1.5
        @writeSound: "lengthen 1"
        selectObject: mono
        random_initializeWithSeedUnsafelyButPredictably (1)
        Lengthen (overlap-add): 60, 400, 0.7
        @writeSound: "lengthen 2"
        selectObject: mono
        random_initializeWithSeedUnsafelyButPredictably (1)
        Lengthen (overlap-add): 120, 500, 2.75
        @writeSound: "lengthen 3"
        removeObject: mono
        for kind to 3
            for channel to ny
                selectObject: s
                one = Extract one channel: channel
                @noise: kind
                @writeSound: "noise " + string$ (kind) + " " + string$ (channel - 1)
                removeObject: one
            endfor
        endfor
    endif
    selectObject: s
    dB = Get intensity (dB)
    appendFileLine: txt$, "intensity", tab$, dB
    for channel to ny
        for i from 0 to 24
            t = (i - 1) / 21.7 * duration
            selectObject: s
            crossing = Get nearest zero crossing: channel, t
            appendFileLine: txt$, "crossing", tab$, channel - 1, tab$, t, tab$, crossing
        endfor
    endfor
    removeObject: s
endfor
