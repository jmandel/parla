# Resampled sounds. Lines: a keyword, then tab-separated numbers. "setting" gives the rate, the precision and the time
# axis; "samples" for each channel the first 60, every 97th, and the last 60.
form: "Measure resampling"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
rates# = { 11000, 10000, 16000, 8000, 0, 47123, 16000 }
precisions# = { 50, 50, 50, 50, 50, 50, 1 }
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    channels = Get number of channels
    original = Get sampling frequency
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (rates#)
        # Rate 0 stands for doubling, which Praat does in a different way.
        rate = if rates# [setting] = 0 then 2 * original else rates# [setting] fi
        selectObject: sound
        resampled = Resample: rate, precisions# [setting]
        n = Get number of samples
        x1 = Get time from sample number: 1
        dx = Get sampling period
        appendFileLine: out$, "setting", tab$, string$ (rate), tab$, precisions# [setting], tab$, n, tab$, string$ (dx), tab$, string$ (x1)
        for channel to channels
            line$ = "samples"
            for i to n
                if i <= 60 or i > n - 60 or i mod 97 = 0
                    line$ = line$ + tab$ + string$ (object [resampled, channel, i])
                endif
            endfor
            appendFileLine: out$, line$
        endfor
        removeObject: resampled
    endfor
    removeObject: sound
endfor
