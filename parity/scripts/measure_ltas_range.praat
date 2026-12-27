# Long-term average spectra of parts of the recordings. Lines: "ltas", then tab-separated the bandwidth, start and end
# of the part, the highest frequency, the centre of the first band, and the level of every band.
form: "Measure LTAS of ranges"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/ltas_range"
endform
files$# = fileNames$# (audio$ + "/*.wav")
bandwidths# = { 100, 50, 220 }
starts# = { 0.21, 0.5, 0.087 }
ends# = { 0.68, 0.93, 0.31 }
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for k to size (bandwidths#)
        start = starts# [k] * duration
        end = ends# [k] * duration
        selectObject: sound
        part = Extract part: start, end, "rectangular", 1, "no"
        ltas = To Ltas: bandwidths# [k]
        n = Get number of bins
        highest = Get highest frequency
        x1 = Get frequency from bin number: 1
        line$ = "ltas" + tab$ + string$ (bandwidths# [k]) + tab$ + string$ (start) + tab$ + string$ (end) + tab$ + string$ (highest) + tab$ + string$ (x1)
        for i to n
            value = Get value in bin: i
            line$ = line$ + tab$ + string$ (value)
        endfor
        appendFileLine: out$, line$
        removeObject: part, ltas
    endfor
    removeObject: sound
endfor
