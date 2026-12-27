# Everything in praatrs's measurements panel, from Praat's analyses of the whole recording, by Praat's own queries.
# Lines: "set" number; then for each range "range" from to, and for each moment "at" time,
# followed by the values, one line for each kind. Settings are repeated in crates/praatrs-core/tests/analyses.rs.
form: "Measure analyses"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/analyses"
endform

units$# = { "Hertz", "mel", "semitones re 100 Hz", "ERB" }
files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    out$ = output$ + "/" + (files$# [ifile] - ".wav") + ".txt"
    writeFile: out$, ""
    sound = Read from file: audio$ + "/" + files$# [ifile]
    duration = Get total duration
    for set to 3
        appendFileLine: out$, "set", tab$, set
        @analyse
        if ok
            @range: 0, duration
            for i to 6
                start = (0.13 * i) * duration
                @range: start, start + duration / (2 + 3 * i)
            endfor
            for i to 12
                @at: duration * i / 12.7
            endfor
        else
            appendFileLine: out$, "refused"
        endif
        for i to numberOfObjects
            removeObject: objects [i]
        endfor
    endfor
    removeObject: sound
endfor

procedure add: .type$
    if numberOfSelected (.type$) = 0 or numberOfSelected ("Sound") = 1
        ok = 0
    else
        numberOfObjects += 1
        objects [numberOfObjects] = selected (.type$)
        selected = objects [numberOfObjects]
    endif
    selectObject: sound
endproc

procedure analyse
    ok = 1
    numberOfObjects = 0
    selectObject: sound
    if set = 1
        nocheck To Pitch (filtered autocorrelation): 0, 50, 800, 15, "no", 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
    elsif set = 2
        nocheck To Pitch (raw autocorrelation): 0.01, 75, 500, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
    else
        nocheck To Pitch (raw cross-correlation): 0, 100, 600, 8, "yes", 0.05, 0.4, 0.02, 0.3, 0.2
    endif
    @add: "Pitch"
    pitch = selected
    if set = 1
        nocheck To Formant (burg): 0, 5, 5500, 0.025, 50
    elsif set = 2
        nocheck To Formant (burg): 0.01, 4.5, 5000, 0.03, 60
    else
        nocheck To Formant (burg): 0.005, 3, 3500, 0.02, 100
    endif
    @add: "Formant"
    formant = selected
    if set = 1
        nocheck To Intensity: 100, 0, "yes"
    elsif set = 2
        nocheck To Intensity: 75, 0.01, "yes"
    else
        nocheck To Intensity: 150, 0.004, "no"
    endif
    @add: "Intensity"
    intensity = selected
    if set = 1
        nocheck To Harmonicity (cc): 0.01, 75, 0.1, 1
    elsif set = 2
        nocheck To Harmonicity (ac): 0.01, 75, 0.1, 4.5
    else
        nocheck To Harmonicity (cc): 0.007, 120, 0.05, 1
    endif
    @add: "Harmonicity"
    harmonicity = selected
    # Voice quality has its own pitch analysis.
    nocheck To Pitch (raw cross-correlation): 0, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
    @add: "Pitch"
    voicePitch = selected
    if ok
        selectObject: sound, voicePitch
        pulses = To PointProcess (cc)
        numberOfObjects += 1
        objects [numberOfObjects] = pulses
    endif
endproc

procedure range: .from, .to
    .to = min (.to, duration)
    appendFileLine: out$, "range", tab$, .from, tab$, .to
    selectObject: pitch
    for .u to 4
        .mean = Get mean: .from, .to, units$# [.u]
        .median = Get quantile: .from, .to, 0.5, units$# [.u]
        # Praat has no command for these units; "semitones" stands for all semitone units.
        .sd$ = if .u = 3 then "semitones" else units$# [.u] fi
        .sd = Get standard deviation: .from, .to, .sd$
        .min = Get minimum: .from, .to, units$# [.u], "parabolic"
        .max = Get maximum: .from, .to, units$# [.u], "parabolic"
        appendFileLine: out$, "pitch", tab$, .mean, tab$, .median, tab$, .sd, tab$, .min, tab$, .max
    endfor
    selectObject: formant
    for .n to 5
        .mean = Get mean: .n, .from, .to, "hertz"
        .median = Get quantile: .n, .from, .to, "hertz", 0.5
        .sd = Get standard deviation: .n, .from, .to, "hertz"
        .bandwidth = Get quantile of bandwidth: .n, .from, .to, "hertz", 0.5
        appendFileLine: out$, "formant", tab$, .mean, tab$, .median, tab$, .sd, tab$, .bandwidth
    endfor
    selectObject: intensity
    .mean = Get mean: .from, .to, "energy"
    .min = Get minimum: .from, .to, "parabolic"
    .max = Get maximum: .from, .to, "parabolic"
    appendFileLine: out$, "intensity", tab$, .mean, tab$, .min, tab$, .max
    selectObject: harmonicity
    .mean = Get mean: .from, .to
    appendFileLine: out$, "harmonicity", tab$, .mean
    selectObject: pulses
    .jitter = Get jitter (local): .from, .to, 0.8 / 600, 1.25 / 75, 1.3
    plusObject: sound
    .shimmer = Get shimmer (local): .from, .to, 0.8 / 600, 1.25 / 75, 1.3, 1.6
    appendFileLine: out$, "voice", tab$, .jitter, tab$, .shimmer
endproc

procedure at: .t
    appendFileLine: out$, "at", tab$, .t
    selectObject: pitch
    for .u to 4
        .value [.u] = Get value at time: .t, units$# [.u], "linear"
    endfor
    appendFileLine: out$, "pitch_at", tab$, .value [1], tab$, .value [2], tab$, .value [3], tab$, .value [4]
    selectObject: formant
    for .n to 5
        .frequency = Get value at time: .n, .t, "hertz", "Linear"
        .bandwidth = Get bandwidth at time: .n, .t, "hertz", "Linear"
        appendFileLine: out$, "formant_at", tab$, .frequency, tab$, .bandwidth
    endfor
    selectObject: intensity
    .cubic = Get value at time: .t, "cubic"
    .linear = Get value at time: .t, "linear"
    appendFileLine: out$, "intensity_at", tab$, .cubic, tab$, .linear
    # Praat would interpolate with the -200 dB of silent frames. praatrs treats them as undefined, as in Pitch.
    selectObject: harmonicity
    .nx = Get number of frames
    .frame = Get frame number from time: .t
    .value = undefined
    .near = round (.frame)
    if .near >= 1 and .near <= .nx
        .value = Get value in frame: .near
        .far = if .frame < .near then .near - 1 else .near + 1 fi
        if .value = -200
            .value = undefined
        elsif .far >= 1 and .far <= .nx
            .other = Get value in frame: .far
            if .other <> -200
                .value += abs (.frame - .near) * (.other - .value)
            endif
        endif
    endif
    appendFileLine: out$, "harmonicity_at", tab$, .value
endproc
