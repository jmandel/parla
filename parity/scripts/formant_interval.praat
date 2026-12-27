# The best formant ceiling for a stretch. Praat's own commands for this (Get optimal formant ceiling, To Formant
# (interval) and its variants) stop with a fault in 7.0.04: Sound_to_Formant_common uses a sound before it exists. So
# this takes the steps of Sound_to_Formant_interval one by one with other commands.
# Lines: a keyword, then tab-separated numbers. "interval" gives the setting, its values and the range; "stress" the
# ceiling, and the stress times the factor for the constraints; "best" the best ceiling; "frame" its formants;
# "smoothest" says that Extract smoothest part gives the same, or where it does not, which frames.
# Included by measure_formant_interval.praat. Writes to out$.

procedure frames: .key$
    .formant = selected ()
    .n = Get number of frames
    .t1 = Get time from frame number: 1
    @line: "part", { .n, .t1 }
    .table = Down to Table: "no", "no", 1, "yes", 17, "yes", 11, "yes"
    for .i to .n
        .count = Get value: .i, "nformants"
        .line$ = .key$
        for .k to .count
            .f$ = Get value: .i, "F" + string$ (.k) + "(Hz)"
            .b$ = Get value: .i, "B" + string$ (.k) + "(Hz)"
            .line$ = .line$ + tab$ + .f$ + tab$ + .b$
        endfor
        appendFileLine: out$, .line$
    endfor
    removeObject: .table, .formant
endproc

procedure line: .key$, .values#
    .line$ = .key$
    for .i to size (.values#)
        .line$ = .line$ + tab$ + string$ (.values# [.i])
    endfor
    appendFileLine: out$, .line$
endproc

procedure formant_interval: .sound
    selectObject: .sound
    duration = Get total duration
    nyquist = Get sampling frequency
    nyquist = nyquist / 2
    for setting to 3
        window = 0.015
        step = 0.0025
        lowest = 4500
        highest = min (6500, nyquist)
        ceilings = 11
        tracks = 4
        coefficients = 4
        deviations = 1
        power = 1.5
        if setting = 2
            window = 0.025
            step = 0.005
            lowest = 4000
            highest = min (7000, nyquist)
            ceilings = 5
            tracks = 3
            coefficients = 3
            deviations = 1.5
            power = 1.25
        endif
        # Within the recording, and one that begins with it, so that the windows reach beyond its start.
        starts# = { 0.4 * duration, 0.6 * duration, 0 }
        ends# = { 0.4 * duration + 0.02, min (0.6 * duration + 0.06, duration), 0.045 }
        for range to 3
            t1 = starts# [range]
            t2 = ends# [range]
            @line: "interval", { setting, window, step, lowest, highest, ceilings, tracks, coefficients, deviations, power, t1, t2 }
            selectObject: .sound
            part = Extract part: t1 - window + step / 2, t2 + window + step / 2, "rectangular", 1, "yes"
            resampled = Resample: 2 * highest, 50
            formants# = zero# (ceilings)
            best = 0
            least = 1e28
            for i to ceilings
                ceiling = lowest + (i - 1) * (highest - lowest) / (ceilings - 1)
                selectObject: resampled
                if abs (ceiling / highest - 1) < 1e-12
                    own = Copy: "own"
                else
                    own = Resample: 2 * ceiling, 50
                endif
                if setting = 3
                    lpc = noprogress To LPC (robust): 10, window, step, 50, 1.5, 3, 0.0000001
                else
                    lpc = noprogress To LPC (burg): 10, window, step, 50
                endif
                formant = noprogress To Formant
                formants# [i] = formant
                modeler = To FormantModeler: t1, t2, tracks, coefficients - 1
                Set parameter values to zero: 1, tracks, deviations
                stress = Get stress: 1, tracks, 0, power
                factor = 1
                if setting = 2
                    factor = Get formants constraints factor: 400, 500, 1000, 1500, 2700
                elsif setting = 3
                    factor = Get formants constraints factor: 100, 1200, 0, 5000, 1000
                endif
                @line: "stress", { ceiling, stress * factor }
                if stress <> undefined and stress * factor < least
                    least = stress * factor
                    best = i
                endif
                removeObject: own, lpc, modeler
            endfor
            if best > 0
                @line: "best", { lowest + (best - 1) * (highest - lowest) / (ceilings - 1) }
                selectObject: formants# [best]
                # Of one Formant this is just the part.
                Extract smoothest part: t1, t2, tracks, coefficients - 1, "One over bandwidth", deviations, power
                @frames: "frame"
                selectObject: formants#
                if setting = 1
                    Extract smoothest part: t1, t2, tracks, coefficients - 1, "One over bandwidth", deviations, power
                elsif setting = 2
                    Extract smoothest part (constrained): t1, t2, tracks, coefficients - 1, "One over bandwidth", deviations, power, 400, 500, 1000, 1500, 2700
                else
                    Extract smoothest part (constrained): t1, t2, tracks, coefficients - 1, "One over bandwidth", deviations, power, 100, 1200, 0, 5000, 1000
                endif
                @frames: "smoothest"
            endif
            removeObject: part, resampled, formants#
        endfor
    endfor
endproc
