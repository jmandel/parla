# Included by measure_arbitrary_*.praat, which list the frames in which Praat contradicts itself: next to digital
# silence, the formants or the pitch change if the recording is only made louder or softer, because they depend on
# rounding errors. Only the comparisons in WebAssembly read these lists; see docs/SPEC.md.
#
# Lines: "arbitrary", then tab-separated the number of the analysis (from 1, in the order of the comparison), the
# number of the frame (from 1), how loud it is (dB, relative to the loudest of the recording; undefined if every
# sample is 0), and for pitch whether
# the strength of the chosen candidate changes too, by more than 1e-6 (1) or not (0).

# For peaks in smoothed cepstrograms, the last is 0. For cepstrograms, it is 0 too, and the quefrency bin follows (from 0): there it is single cells.

# Powers of two would change no rounding.
loudness# = { 0.9, 1.1, 0.77, 1.3, 0.6180339 }

procedure open: .file$
    sounds [0] = Read from file: .file$
    for .k to size (loudness#)
        selectObject: sounds [0]
        sounds [.k] = Copy: "scaled"
        .factor = loudness# [.k]
        Formula: ~ self * .factor
    endfor
    selectObject: sounds [0]
    loudest = Get absolute extremum: 0, 0, "none"
    analysis = 0
endproc

procedure close
    for .k from 0 to size (loudness#)
        removeObject: sounds [.k]
    endfor
endproc

procedure list: .frame, .level, .strength$
    appendFileLine: out$, "arbitrary", tab$, analysis, tab$, .frame, tab$, fixed$ (.level, 1), tab$, .strength$
endproc

# Lists frames in which the number of formants changes, a frequency by more than 1e-6 or a bandwidth by more than 1e-5.
procedure formants: .step, .formants, .ceiling, .window, .emphasis
    analysis += 1
    for .k from 0 to size (loudness#)
        selectObject: sounds [.k]
        .formant = noprogress To Formant (burg): .step, .formants, .ceiling, .window, .emphasis
        .n = Get number of frames
        .most = Get maximum number of formants
        .table = Down to Table: "no", "no", 1, "yes", 17, "yes", 11, "yes"
        .counts# = Get all numbers in column: "nformants"
        .f## = zero## (.n, .most + 1)
        .b## = zero## (.n, .most + 1)
        for .i to .n
            for .j to .counts# [.i]
                .f## [.i, .j] = Get value: .i, "F" + string$ (.j) + "(Hz)"
                .b## [.i, .j] = Get value: .i, "B" + string$ (.j) + "(Hz)"
            endfor
        endfor
        if .k = 0
            .levels# = Get all numbers in column: "intensity"
            .highest = max (.levels#)
            .ownCounts# = .counts#
            .ownF## = .f##
            .ownB## = .b##
            .changes# = zero# (.n)
        else
            for .i to .n
                if .counts# [.i] <> .ownCounts# [.i]
                    .changes# [.i] = 1
                else
                    for .j to .counts# [.i]
                        if abs (.f## [.i, .j] - .ownF## [.i, .j]) > 1e-6 * .ownF## [.i, .j] or
                        ... abs (.b## [.i, .j] - .ownB## [.i, .j]) > 1e-5 * .ownB## [.i, .j]
                            .changes# [.i] = 1
                        endif
                    endfor
                endif
            endfor
        endif
        removeObject: .formant, .table
    endfor
    for .i to .n
        if .changes# [.i]
            @list: .i, 10 * log10 (.levels# [.i] / .highest), "0"
        endif
    endfor
endproc

# Lists the cells of a cepstrogram, among those that are compared, that change by more than 1e-6 dB, or if they are
# more than 100 dB below the maximum, by more than 1e-6 of it. The loudness itself changes only quefrency 0, which is
# left out here.
procedure cepstrogram: .floor, .step, .maximum, .emphasis
    analysis += 1
    selectObject: sounds [0]
    .duration = Get total duration
    if .duration >= 6 / .floor
        for .k from 0 to size (loudness#)
            selectObject: sounds [.k]
            .cepstrogram = noprogress To PowerCepstrogram: .floor, .step, .maximum, .emphasis
            if .k = 0
                .n = Get number of frames
                .x1 = Get time from frame number: 1
            endif
            .m [.k] = To Matrix
            removeObject: .cepstrogram
        endfor
        selectObject: .m [0]
        .bins = Get number of rows
        .highest = Get maximum
        @stride: .n * .bins
        .i = 0
        while .i < .n * .bins
            .frame = .i div .bins + 1
            .bin = .i mod .bins
            .own = object [.m [0], .bin + 1, .frame]
            .changes = 0
            for .k to size (loudness#)
                .other = object [.m [.k], .bin + 1, .frame]
                if .own > 1e-10 * .highest
                    .changes = .changes or .other <= 0 or abs (10 * log10 (.other / .own)) > 1e-6
                else
                    .changes = .changes or abs (.other - .own) > 1e-6 * .highest
                endif
            endfor
            if .changes and .bin > 0
                selectObject: sounds [0]
                .time = .x1 + (.frame - 1) * .step
                .peak = Get absolute extremum: .time - 1.5 / .floor, .time + 1.5 / .floor, "none"
                @list: .frame, 20 * log10 (.peak / loudest), "0" + tab$ + string$ (.bin)
            endif
            .i = .i + stride.stride
        endwhile
        for .k from 0 to size (loudness#)
            removeObject: .m [.k]
        endfor
    endif
endproc
