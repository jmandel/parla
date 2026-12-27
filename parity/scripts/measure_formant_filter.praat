# Formant filters, and how loud formants are in a spectrogram. Lines: a keyword, then tab-separated numbers.
# "filter": the settings (window length, time step, first frequency, distance, maximum frequency, relative bandwidth,
# pitch floor and ceiling), number of frames, time step, time of the first frame, number of filters, their distance and
# the first frequency; "cell": number of the frame and of the filter (from 0), and dB; "tier": number of the formant, then
# time and value of each point of the IntensityTier; with the standard formants and spectrogram.
form: "Measure formant filters"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
windows# = { 0.015, 0.01, 0.03 }
steps# = { 0.005, 0.02, 0.031 }
firsts# = { 100, 50, 300 }
distances# = { 50, 120, 77.7 }
maxima# = { 0, 5000, 30000 }
bandwidths# = { 1.1, 0.7, 2 }
floors# = { 75, 60, 150 }
ceilings# = { 600, 400, 500 }
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for k to size (windows#)
        if duration > 3 / floors# [k]
            selectObject: sound
            filter = noprogress To FormantFilter: windows# [k], steps# [k], firsts# [k], distances# [k], maxima# [k], bandwidths# [k], floors# [k], ceilings# [k]
            matrix = To Matrix
            nx = Get number of columns
            dx = Get column distance
            x1 = Get x of column: 1
            ny = Get number of rows
            dy = Get row distance
            y1 = Get y of row: 1
            line$ = "filter" + tab$ + string$ (windows# [k]) + tab$ + string$ (steps# [k]) + tab$ + string$ (firsts# [k])
            line$ = line$ + tab$ + string$ (distances# [k]) + tab$ + string$ (maxima# [k]) + tab$ + string$ (bandwidths# [k])
            line$ = line$ + tab$ + string$ (floors# [k]) + tab$ + string$ (ceilings# [k])
            line$ = line$ + tab$ + string$ (nx) + tab$ + string$ (dx) + tab$ + string$ (x1)
            line$ = line$ + tab$ + string$ (ny) + tab$ + string$ (dy) + tab$ + string$ (y1)
            appendFileLine: out$, line$
            cells = nx * ny
            stride = max (1, cells div 400)
            i = 0
            while i < cells
                frame = i div ny
                band = i mod ny
                appendFileLine: out$, "cell", tab$, frame, tab$, band, tab$, object [matrix, band + 1, frame + 1]
                i = i + stride
            endwhile
            removeObject: filter, matrix
        endif
    endfor

    selectObject: sound
    spectrogram = noprogress To Spectrogram: 0.005, 5000, 0.002, 20, "Gaussian"
    selectObject: sound
    formant = noprogress To Formant (burg): 0.02, 5, 5500, 0.025, 50
    for n to 5
        selectObject: formant, spectrogram
        tier = To IntensityTier: n
        points = Get number of points
        line$ = "tier" + tab$ + string$ (n)
        for i to points
            time = Get time from index: i
            value = Get value at index: i
            line$ = line$ + tab$ + string$ (time) + tab$ + string$ (value)
        endfor
        appendFileLine: out$, line$
        removeObject: tier
    endfor
    removeObject: sound, spectrogram, formant
endfor
