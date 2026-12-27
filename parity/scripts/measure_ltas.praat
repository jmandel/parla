# Long-term average spectra with several bandwidths. Lines: "ltas", then tab-separated the bandwidth,
# the highest frequency, the centre of the first band, and the level of every band.
form: "Measure LTAS"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
bandwidths# = { 100, 37.3, 250 }
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (bandwidths#)
        selectObject: sound
        ltas = To Ltas: bandwidths# [setting]
        n = Get number of bins
        line$ = ""
        for i to n
            value = Get value in bin: i
            line$ = line$ + tab$ + string$ (value)
        endfor
        highest = Get highest frequency
        x1 = Get frequency from bin number: 1
        appendFileLine: out$, "ltas", tab$, bandwidths# [setting], tab$, string$ (highest), tab$, string$ (x1), line$
        removeObject: ltas
    endfor
    removeObject: sound
endfor
