# Spectrograms (Gaussian window) for several settings. Lines: a keyword, then tab-separated numbers.
# After "setting" comes "refused" if the recording is too short, or else "axes" (and the maximum) and "cells",
# 700 of them spread over the whole.
form: "Measure spectrogram"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
windows# = { 0.005, 0.03, 0.03, 0.008, 0.0125 }
tops# = { 5000, 4000, 8000, 30000, 5500 }
timeSteps# = { 0.002, 0.002, 0.01, 0.0001, 0.004 }
frequencySteps# = { 20, 5, 200, 50, 100 }
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (windows#)
        appendFileLine: out$, "setting", tab$, windows# [setting], tab$, tops# [setting], tab$, timeSteps# [setting], tab$, frequencySteps# [setting]
        if duration < 2 * windows# [setting]
            appendFileLine: out$, "refused"
        else
            selectObject: sound
            spectrogram = noprogress To Spectrogram: windows# [setting], tops# [setting], timeSteps# [setting], frequencySteps# [setting], "Gaussian"
            nt = Get number of frames
            dt = Get time step
            t1 = Get time from frame number: 1
            matrix = To Matrix
            nf = Get number of rows
            df = Get row distance
            f1 = Get y of row: 1
            fmax = Get highest y
            maximum = Get maximum
            appendFileLine: out$, "axes", tab$, nt, tab$, string$ (dt), tab$, string$ (t1), tab$, nf, tab$, string$ (df), tab$, string$ (f1), tab$, string$ (fmax), tab$, string$ (maximum)
            line$ = "cells"
            for k from 0 to 699
                cell = (k * 100003) mod (nt * nf)
                line$ = line$ + tab$ + string$ (object [matrix, 1 + cell mod nf, 1 + cell div nf])
            endfor
            appendFileLine: out$, line$
            removeObject: spectrogram, matrix
        endif
    endfor
    removeObject: sound
endfor
