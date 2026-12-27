# Included by measure_arbitrary_pitch.praat and measure_arbitrary_candidates.praat, in place of pitch_analysis.praat.
# Lists frames in which a frequency changes by more than 1e-6: of the chosen candidate, or with allCandidates = 1 of any,
# or their number.
procedure analyse: .method, .step, .floor, .ceiling, .candidates, .accurate, .attenuation, .silence, .voicing, .octave, .jump, .change
    analysis += 1
    for .k from 0 to size (loudness#)
        selectObject: sounds [.k]
        @toPitch: .method, .step, .floor, .ceiling, .candidates, .accurate, .attenuation, .silence, .voicing, .octave, .jump, .change
        .pitch [.k] = toPitch.pitch
    endfor
    if .pitch [0]
        selectObject: .pitch [0]
        .n = Get number of frames
        for .frame to .n
            selectObject: .pitch [0]
            .time = Get time from frame number: .frame
            .m## = Get all candidates in frame: .frame
            .count = if allCandidates then numberOfColumns (.m##) else 1 fi
            .changes = 0
            .strength = 0
            for .k to size (loudness#)
                selectObject: .pitch [.k]
                .other## = Get all candidates in frame: .frame
                if abs (.other## [2, 1] - .m## [2, 1]) > 1e-6
                    .strength = 1
                endif
                if allCandidates and numberOfColumns (.other##) <> .count
                    .changes = 1
                else
                    for .i to .count
                        if abs (.other## [1, .i] - .m## [1, .i]) > 1e-6 * .m## [1, .i]
                            .changes = 1
                        endif
                    endfor
                endif
            endfor
            if .changes
                selectObject: sounds [0]
                .peak = Get absolute extremum: .time - 1 / .floor, .time + 1 / .floor, "none"
                @list: .frame, 20 * log10 (.peak / loudest), string$ (.strength)
            endif
        endfor
        for .k from 0 to size (loudness#)
            removeObject: .pitch [.k]
        endfor
    endif
endproc
