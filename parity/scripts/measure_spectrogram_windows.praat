# Spectrograms with the windows other than the Gaussian, in the format of measure_spectrogram.praat; "setting" ends with
# the number of the shape, and there are 120 cells.
form: "Measure spectrogram"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
shapes$# = { "square (rectangular)", "Hamming (raised sine-squared)", "Bartlett (triangular)", "Welch (parabolic)",
... "Hanning (sine-squared)" }
windows# = { 0.005, 0.03 }
tops# = { 5000, 8000 }
timeSteps# = { 0.002, 0.01 }
frequencySteps# = { 20, 200 }
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for shape to size (shapes$#)
        for setting to size (windows#)
            appendFileLine: out$, "setting", tab$, windows# [setting], tab$, tops# [setting], tab$, timeSteps# [setting], tab$, frequencySteps# [setting], tab$, shape - 1
            if duration < windows# [setting]
                appendFileLine: out$, "refused"
            else
                selectObject: sound
                spectrogram = noprogress To Spectrogram: windows# [setting], tops# [setting], timeSteps# [setting], frequencySteps# [setting], shapes$# [shape]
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
                for k from 0 to 119
                    cell = (k * 100003) mod (nt * nf)
                    line$ = line$ + tab$ + string$ (object [matrix, 1 + cell mod nf, 1 + cell div nf])
                endfor
                appendFileLine: out$, line$
                removeObject: spectrogram, matrix
            endif
        endfor
    endfor
    removeObject: sound
endfor
