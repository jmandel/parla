# FormantPath: formants with several ceilings, and the path through them. Included by
# measure_formant_path.praat. Writes to out$. Lines: a keyword, then tab-separated numbers.
# "setting" gives the number of the setting, its values and the frame axis; "ceilings" all of them.

procedure line: .key$, .values#
    .line$ = .key$
    for .i to size (.values#)
        .line$ = .line$ + tab$ + string$ (.values# [.i])
    endfor
    appendFileLine: out$, .line$
endproc

# The path as intervals: end time and label. After Set path, Praat writes the ceiling itself as the label, not its
# number, and cannot extract the Formant any more. No command gives the path, only the file does.
procedure path: .key$
    selectObject: path
    .file$ = out$ + ".path"
    Save as text file: .file$
    .text$ = readFile$ (.file$)
    deleteFile: .file$
    .text$ = mid$ (.text$, rindex (.text$, "intervals: size"), length (.text$))
    .n = extractNumber (.text$, "size = ")
    .line$ = .key$
    for .i to .n
        .text$ = mid$ (.text$, index (.text$, "xmax = "), length (.text$))
        .end$ = extractWord$ (.text$, "xmax = ")
        .label$ = extractWord$ (.text$, "text = """) - """"
        .line$ = .line$ + tab$ + .end$ + tab$ + .label$
        .text$ = mid$ (.text$, 7, length (.text$))
    endfor
    appendFileLine: out$, .line$
endproc

procedure matrix: .key$
    .m = selected ()
    .rows = Get number of rows
    .columns = Get number of columns
    for .i to .rows
        .line$ = .key$
        for .j to .columns
            .value = object [.m, .i, .j]
            .line$ = .line$ + tab$ + string$ (.value)
        endfor
        appendFileLine: out$, .line$
    endfor
    removeObject: .m
endproc

procedure frames: .formant, .key$
    selectObject: .formant
    .n = Get number of frames
    .table = Down to Table: "no", "no", 1, "yes", 17, "yes", 11, "yes"
    for .i to .n
        .count = Get value: .i, "nformants"
        .value$ = Get value: .i, "intensity"
        .line$ = .key$ + tab$ + .value$
        for .k to .count
            .f$ = Get value: .i, "F" + string$ (.k) + "(Hz)"
            .b$ = Get value: .i, "B" + string$ (.k) + "(Hz)"
            .line$ = .line$ + tab$ + .f$ + tab$ + .b$
        endfor
        appendFileLine: out$, .line$
    endfor
    removeObject: .table
endproc

procedure formant_path: .sound
    selectObject: .sound
    duration = Get total duration
    rate = Get sampling frequency
    # Praat's path finder stops with a fault where no candidate has formants.
    extremum = Get absolute extremum: 0, 0, "none"
    silent = extremum = 0
    for setting to 3
        selectObject: .sound
        if setting = 1
            ceiling = min (5500, 0.8 * rate / 2)
            @line: "setting", { 1, 0.005, 5, ceiling, 0.025, 50, 0.05, 4 }
            path = noprogress To FormantPath (burg): 0.005, 5, ceiling, 0.025, 50, 0.05, 4
        elsif setting = 2
            ceiling = min (4800, 0.8 * rate / 2)
            @line: "setting", { 2, 0.01, 5.5, ceiling, 0.02, 70, 0.1, 2 }
            path = noprogress To FormantPath (burg): 0.01, 5.5, ceiling, 0.02, 70, 0.1, 2
        else
            ceiling = min (5000, 0.8 * rate / 2)
            @line: "setting", { 3, 0.01, 5, ceiling, 0.025, 50, 0.07, 3 }
            path = noprogress To FormantPath (robust): 0.01, 5, ceiling, 0.025, 50, 1.5, 5, 0.000001, 0.07, 3
        endif
        ceilings# = List ceiling frequencies
        @line: "ceilings", ceilings#

        # Ranges: all, a part, a short part. Few frames give undefined stresses.
        for range to 4
            t1 = { 0, 0.31, 0.47, 0.6 } [range] * duration
            t2 = { 0, 0.72 * duration, t1 + 0.05, t1 + 0.012 } [range]
            for fit to 3
                selectObject: path
                if fit = 1
                    coefficients# = { 3, 3, 3 }
                    power = 1.25
                elsif fit = 2
                    coefficients# = { 4, 3, 2, 1 }
                    power = 1.5
                else
                    coefficients# = { 2 }
                    power = 1
                endif
                @line: "fit", coefficients#
                selectObject: path
                stresses# = List stress of candidates: t1, t2, coefficients#, power
                best = Get optimal ceiling: t1, t2, coefficients#, power
                @line: "stresses", { t1, t2, power, best }
                @line: "stress", stresses#
                selectObject: path
                table = Down to Table (stresses): t1, t2, coefficients#, power, 12, "no", 6
                for i to size (ceilings#)
                    line$ = "each"
                    for k from 2 to 2 * size (coefficients#)
                        value$ = object$ [table, i, k]
                        line$ = line$ + tab$ + value$
                    endfor
                    appendFileLine: out$, line$
                endfor
                removeObject: table
            endfor
        endfor

        if not silent
            # The third looks only at how the frequencies change.
            for finder to 3
                selectObject: path
                if finder = 1
                    Path finder: 1, 1, 1, 1, 5, 0.035, { 3, 3, 3, 3 }, 1.25
                elsif finder = 2
                    Path finder: 0.5, 0.8, 0.3, 0.2, 3, 0.05, { 4, 3, 2 }, 1.5
                else
                    Path finder: 0, 1, 0, 0, 5, 0.035, { 3, 3 }, 1
                endif
                @path: "path" + string$ (finder)
                if finder < 3
                    selectObject: path
                    formant = Extract Formant
                    if setting > 1 or finder = 1
                        @frames: formant, "frame"
                    endif
                    removeObject: formant
                endif
            endfor
            # Of one analysis with Burg's method and one with the robust method.
            if setting = 2 or setting = 3
                # This command takes the step for its window and the window for its step, so they are exchanged here.
                selectObject: path
                noprogress To Matrix (deltas): 1, 1, 1, 1, 0.035, 5, { 3, 3, 3, 3 }, 1.25
                @matrix: "costs1"
                selectObject: path
                noprogress To Matrix (deltas): 0.5, 0.8, 0.3, 0.2, 0.05, 3, { 4, 3, 2 }, 1.5
                @matrix: "costs2"
                selectObject: path
                noprogress To Matrix (qsums): 4
                @matrix: "quality"
                selectObject: path
                noprogress To Matrix (stress): 0.05, { 4, 3, 2 }, 1.5
                @matrix: "around"
            endif
            # A person's choices.
            selectObject: path
            Path finder: 1, 1, 1, 1, 5, 0.035, { 3, 3, 3, 3 }, 1.25
            Set path: 0.4 * duration, 0.6 * duration, 2
            @path: "set"
            selectObject: path
            Set path: 0.5 * duration, 0.7 * duration, 4
            Set optimal path: 0.1 * duration, 0.45 * duration, { 3, 3, 3 }, 1.25
            @path: "set"
            selectObject: path
            table = Down to Table (optimal interval): 0.31 * duration, 0.55 * duration, { 3, 3, 3 }, 1.25, "yes", "yes", 12, "no", 3, "yes", 9, "yes", "yes", "yes"
            rows = Get number of rows
            for i to rows
                count = Get value: i, "nformants"
                line$ = "best"
                for k from 1 to 3 + 2 * count
                    value$ = object$ [table, i, k]
                    line$ = line$ + tab$ + value$
                endfor
                value$ = Get value: i, "Ceiling(Hz)"
                appendFileLine: out$, line$, tab$, value$
            endfor
            removeObject: table
        endif
        removeObject: path
    endfor
endproc
