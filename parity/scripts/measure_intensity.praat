# Intensity for several settings: the value in every frame, and queries. Lines: a keyword, then tab-separated numbers.
# After "setting" comes "refused" if the recording is too short, or else "axis".
form: "Measure intensity"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
floors# = { 100, 100, 75, 300, 40, 49, 56, 80, 98, 160, 196, 245 }
steps# = { 0, 0.003, 0.01, 0, 0, 0, 0, 0, 0, 0, 0, 0 }
means# = { 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1 }
# At the floors from here on, the window or the step is a round number of samples in many recordings, so that the last bit of a
# division decides the number of frames. Only the frames are compared.
grid = 5
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for setting to size (floors#)
        floor = floors# [setting]
        appendFileLine: out$, "setting", tab$, floor, tab$, steps# [setting], tab$, means# [setting]
        if duration < 6.4 / floor
            appendFileLine: out$, "refused"
        else
            selectObject: sound
            intensity = To Intensity: floor, steps# [setting], means# [setting]
            n = Get number of frames
            x1 = Get time from frame number: 1
            dx = Get time step
            appendFileLine: out$, "axis", tab$, n, tab$, string$ (dx), tab$, string$ (x1)
            line$ = "frames"
            for i to n
                value = Get value in frame: i
                line$ = line$ + tab$ + string$ (value)
            endfor
            appendFileLine: out$, line$
            if setting < grid
            # Whole recording, part, ranges between two frames, and beyond the first frame.
            froms# = { 0, 0.31 * duration, 0.503 * duration, 0.5 * duration, 0 }
            tos# = { 0, 0.72 * duration, 0.504 * duration, 0.5 * duration + 0.01, 0.02 }
            for range to size (froms#)
                tmin = froms# [range]
                tmax = tos# [range]
                energy = Get mean: tmin, tmax, "energy"
                sones = Get mean: tmin, tmax, "sones"
                decibels = Get mean: tmin, tmax, "dB"
                median = Get quantile: tmin, tmax, 0.5
                lowest = Get minimum: tmin, tmax, "parabolic"
                highest = Get maximum: tmin, tmax, "parabolic"
                appendFileLine: out$, "range", tab$, string$ (tmin), tab$, string$ (tmax), tab$, string$ (energy), tab$, string$ (sones), tab$, string$ (decibels), tab$, string$ (median), tab$, string$ (lowest), tab$, string$ (highest)
            endfor
            for t from 0 to 31
                time = duration * t / 31
                value = Get value at time: time, "cubic"
                appendFileLine: out$, "time", tab$, string$ (time), tab$, string$ (value)
            endfor
            endif
            removeObject: intensity
        endif
    endfor
    removeObject: sound
endfor
