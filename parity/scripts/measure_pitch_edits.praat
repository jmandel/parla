# What a person can do with a Pitch: the commands of the PitchEditor, and those that change the whole contour.
# The former need praat/pitch_editor.cpp, which gives them names. Lines: a keyword, then tab-separated numbers.
# "analysis" gives the number of the pitch settings; "do" the number of what was done to a fresh copy; "f" the contour in
# Hz, 0 = voiceless; "strength" that of the chosen candidates; "slopes" the mean absolute slope in Hz, mel, semitones and
# ERB, and the slope without octave jumps.
form: "Measure pitch edits"
    sentence: "Audio", ""
    sentence: "Output", ""
endform

procedure contour: .number
    selectObject: pitch
    f# = List values in all frames: "Hertz"
    .line$ = "f"
    for .i to size (f#)
        .line$ = .line$ + tab$ + if f# [.i] = undefined then "0" else string$ (f# [.i]) fi
    endfor
    s1 = Get mean absolute slope: "Hertz"
    s2 = Get mean absolute slope: "mel"
    s3 = Get mean absolute slope: "semitones"
    s4 = Get mean absolute slope: "ERB"
    s5 = Get slope without octave jumps
    appendFileLine: out$, "do", tab$, .number
    appendFileLine: out$, .line$
    appendFileLine: out$, "slopes", tab$, string$ (s1), tab$, string$ (s2), tab$, string$ (s3), tab$, string$ (s4), tab$, string$ (s5)
endproc

procedure strengths
    selectObject: pitch
    .line$ = "strength"
    for .i to n
        .m## = Get all candidates in frame: .i
        .line$ = .line$ + tab$ + string$ (.m## [2, 1])
    endfor
    appendFileLine: out$, .line$
endproc

# A copy to work on.
procedure fresh
    selectObject: measured
    pitch = Copy: "p"
endproc

procedure done: .number
    @contour: .number
    removeObject: pitch
endproc

# Replaces the pitch by what a command makes of it.
procedure becomes: .result
    removeObject: pitch
    pitch = .result
    selectObject: pitch
endproc

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    for analysis to 3
        selectObject: sound
        if analysis = 1
            measured = noprogress To Pitch (raw autocorrelation): 0, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
        elsif analysis = 2
            measured = noprogress To Pitch (filtered autocorrelation): 0.01, 50, 800, 15, "no", 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
        else
            # Low costs of jumps and many candidates give octave errors.
            measured = noprogress To Pitch (raw cross-correlation): 0.007, 60, 1000, 20, "no", 0.01, 0.2, 0.002, 0.01, 0.01
        endif
        appendFileLine: out$, "analysis", tab$, analysis
        n = Get number of frames
        t1 = 0.2 * duration
        t2 = 0.7 * duration
        t3 = 0.45 * duration

        @fresh
        @contour: 0
        # Slopes of a part: outside it nothing is voiced.
        Unvoice: 0, t1 - 1e-7
        Unvoice: t2 + 1e-7, duration
        @done: 1
        for step to 4
            @fresh
            if step = 1
                Step: t1, t2, 2
            elsif step = 2
                Step: t1, t2, 0.5
            elsif step = 3
                Step: t1, t2, 1.5
            else
                Step: t1, t2, 1 / 1.5
            endif
            @done: 1 + step
        endfor
        @fresh
        Unvoice: t1, t2
        @done: 6

        # One after the other.
        @fresh
        Step: 0, duration, 2
        Step: t1, duration, 1 / 1.5
        Step: 0, t2, 0.5
        Step: t1, t2, 0.5
        Unvoice: t3, t2
        Step: 0, duration, 2
        # In every fifth frame the candidate nearest to 180 Hz, as if a person clicked there.
        for i to n div 5
            Choose candidate: 5 * i, 180
        endfor
        @contour: 7
        @strengths
        # Then the whole contour.
        result = Kill octave jumps
        @becomes: result
        @contour: 8
        result = Interpolate
        @becomes: result
        @contour: 9
        result = Smooth: 7
        @becomes: result
        @done: 10

        @fresh
        result = Kill octave jumps
        @becomes: result
        @done: 11
        @fresh
        result = Interpolate
        @becomes: result
        @done: 12
        @fresh
        result = Smooth: 10
        @becomes: result
        @done: 13

        @fresh
        Change ceiling: 170
        @contour: 14
        Step: 0, duration, 0.5
        @done: 15

        @fresh
        Path finder: 0.03, 0.45, 0.01, 0.35, 0.14, 600, "no"
        @done: 16
        @fresh
        Path finder: 0.1, 0.6, 0.1, 0.1, 0.4, 250, "no"
        @contour: 17
        Path finder: 0, 0.2, 0.01, 0, 0, 150, "yes"
        @contour: 18
        # Frames that are above the ceiling are voiceless in any case, but here they have the voiceless candidate.
        @strengths
        removeObject: pitch
        removeObject: measured
    endfor
    # The file, long and short, and with changed candidates.
    if files$# [file] = "short.wav" or files$# [file] = "noise_burst.wav"
        selectObject: sound
        measured = noprogress To Pitch (raw autocorrelation): 0.02, 75, 600, 15, "no", 0.03, 0.45, 0.01, 0.35, 0.14
        base$ = output$ + "/" + files$# [file] - ".wav"
        Save as text file: base$ + ".long.Pitch"
        Save as short text file: base$ + ".short.Pitch"
        removeObject: measured
    endif
    removeObject: sound
endfor
