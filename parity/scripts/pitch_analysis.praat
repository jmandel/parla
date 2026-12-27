# Included by measure_pitch.praat and measure_candidates.praat, together with to_pitch.praat.
#
# Lines: a keyword, then tab-separated numbers. "analysis" gives the method (0 filtered ac, 1 raw ac,
# 2 filtered cc, 3 raw cc) and its settings; "refused" if Praat gave an error; "axis" the frames.
# Then for each frame "frame", with frequency (0 = voiceless) and strength: of the chosen candidate,
# or with allCandidates = 1 of each candidate in turn.

procedure analyse: .method, .step, .floor, .ceiling, .candidates, .accurate, .attenuation, .silence, .voicing, .octave, .jump, .change
    appendFileLine: out$, "analysis", tab$, .method, tab$, .step, tab$, .floor, tab$, .ceiling, tab$, .candidates, tab$, .accurate, tab$, .attenuation,
    ... tab$, .silence, tab$, .voicing, tab$, .octave, tab$, .jump, tab$, .change
    selectObject: sound
    @toPitch: .method, .step, .floor, .ceiling, .candidates, .accurate, .attenuation, .silence, .voicing, .octave, .jump, .change
    if toPitch.pitch = 0
        appendFileLine: out$, "refused"
    else
        .nx = Get number of frames
        .dx = Get time step
        .x1 = Get time from frame number: 1
        appendFileLine: out$, "axis", tab$, .nx, tab$, .dx, tab$, .x1
        for .frame to .nx
            .m## = Get all candidates in frame: .frame
            .line$ = "frame"
            for .i to if allCandidates then numberOfColumns (.m##) else 1 fi
                .line$ = .line$ + tab$ + string$ (.m## [1, .i]) + tab$ + string$ (.m## [2, .i])
            endfor
            appendFileLine: out$, .line$
        endfor
        removeObject: toPitch.pitch
    endif
endproc
