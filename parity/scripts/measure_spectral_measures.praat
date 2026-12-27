# Bands and peaks of spectra; slope, peak and trend of long-term average spectra, and those of the voice alone.
form: "Measure spectral measures"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
averaging$# = { "energy", "sones", "dB" }
scale$# = { "linear", "logarithmic" }
fit$# = { "least squares", "robust" }

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    d = Get total duration
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    @range: 0, d
    @range: 0.21 * d, 0.68 * d
    @range: 0.5 * d, 0.93 * d
    removeObject: sound
endfor

procedure range: .from, .to
    selectObject: sound
    part = Extract part: .from, .to, "rectangular", 1, "no"
    appendFileLine: txt$, "range", tab$, .from, tab$, .to
    spectrum = To Spectrum: "yes"
    @bands: 200, 1000, 0, 500, 500, 4000
    @bands: 0, 0, 1234.5, 1240.1, 50, 3000
    @bands: 3000, 12000, 6000, 30000, 0, 0
    .at# = { 1, 130, 512.3, 2000, 7000 }
    for .i to size (.at#)
        .frequency = nocheck Get frequency of nearest maximum: .at# [.i]
        .level = nocheck Get sound pressure level of nearest maximum: .at# [.i]
        appendFileLine: txt$, "peak", tab$, .at# [.i], tab$, .frequency, tab$, .level
    endfor
    removeObject: spectrum

    selectObject: part
    ltas = To Ltas: 100
    @ltas
    selectObject: part
    ltas = To Ltas: 61.7
    @ltas

    @voiced: 75, 600, 5000, 100, 0.0001, 0.02, 1.3, 20
    @voiced: 60, 400, 3300, 47, 0.003, 0.012, 1.1, 35
    @voiced: 100, 500, 7000, 250, 0.0001, 0.02, 2, 5
    removeObject: part
endproc

procedure bands: .f1, .f2, .low1, .low2, .high1, .high2
    selectObject: spectrum
    .density = Get band density: .f1, .f2
    .energy = Get band energy: .f1, .f2
    .densities = Get band density difference: .low1, .low2, .high1, .high2
    .energies = Get band energy difference: .low1, .low2, .high1, .high2
    appendFileLine: txt$, "bands", tab$, .f1, tab$, .f2, tab$, .low1, tab$, .low2, tab$, .high1, tab$, .high2, tab$, .energy, tab$, .density, tab$, .energies, tab$, .densities
endproc

# Of the global ltas, and removes it.
procedure ltas
    for .a to 3
        selectObject: ltas
        .slope1 = Get slope: 0, 1000, 1000, 4000, averaging$# [.a]
        .slope2 = Get slope: 130, 777, 1500, 3210, averaging$# [.a]
        .peak1 = Get local peak height: 1700, 4200, 2400, 3200, averaging$# [.a]
        .peak2 = Get local peak height: 100, 2000, 400, 950, averaging$# [.a]
        appendFileLine: txt$, "averaging ", averaging$# [.a], tab$, .slope1, tab$, .slope2, tab$, .peak1, tab$, .peak2
    endfor
    @trend: 100, 5000
    @trend: 600, 4000
    @trend: 1000, 1210
    selectObject: ltas
    .line = Compute trend line: 600, 4000
    .low = Get value in bin: 1
    .high = Get value in bin: 40
    appendFileLine: txt$, "line", tab$, .low, tab$, .high
    removeObject: .line, ltas
endproc

procedure trend: .f1, .f2
    for .s to 2
        for .f to 2
            selectObject: ltas
            .report$ = Report spectral trend: .f1, .f2, scale$# [.s], fit$# [.f]
            .slope = extractNumber (.report$, "Slope: ")
            .offset = extractNumber (.report$, "Offset: ")
            appendFileLine: txt$, "trend ", .s, " ", .f, tab$, .f1, tab$, .f2, tab$, .slope, tab$, .offset
        endfor
    endfor
endproc

procedure voiced: .floor, .ceiling, .highest, .bandwidth, .shortest, .longest, .factor, .harmonics
    .settings$ = tab$ + string$ (.floor) + tab$ + string$ (.ceiling) + tab$ + string$ (.highest) + tab$ + string$ (.bandwidth) + tab$ + string$ (.shortest) + tab$ + string$ (.longest) + tab$ + string$ (.factor) + tab$ + string$ (.harmonics)
    selectObject: part
    ltas = undefined
    ltas = nocheck noprogress To Ltas (pitch-corrected): .floor, .ceiling, .highest, .bandwidth, .shortest, .longest, .factor
    @values: "voiced", .settings$
    selectObject: part
    .pulses = nocheck noprogress To PointProcess (periodic, cc): .floor, .ceiling
    if .pulses <> undefined
        selectObject: part, .pulses
        ltas = undefined
        ltas = nocheck noprogress To Ltas (only harmonics): .harmonics, .shortest, .longest, .factor
        @values: "harmonics", .settings$
        removeObject: .pulses
    endif
endproc

procedure values: .key$, .line$
    if ltas = undefined
        appendFileLine: txt$, .key$ + " refused", .line$
    else
        selectObject: ltas
        .n = Get number of bins
        .xmax = Get highest frequency
        .line$ = .line$ + tab$ + string$ (.xmax)
        for .i to .n
            .value = Get value in bin: .i
            .line$ = .line$ + tab$ + string$ (.value)
        endfor
        appendFileLine: txt$, .key$, .line$
        removeObject: ltas
    endif
endproc
