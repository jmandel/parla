# Frames whose cepstral peak or trend line is arbitrary in Praat, for the analyses of measure_cepstrum.praat (every 10th
# frame, as there): the values at any two of the six loudnesses differ by more than the tolerance. See arbitrary_frames.praat. Takes some five minutes.
form: "List arbitrary prominence"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_prominence"
endform
include arbitrary_frames.praat
include cepstrum_settings.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [file]
    for set to size (floors#)
        @analyse: floors# [set], cepstrumSteps# [set], maxima# [set], emphases# [set]
    endfor
    @close
endfor

procedure analyse: .floor, .step, .maximum, .emphasis
    selectObject: sounds [0]
    .duration = Get total duration
    if .duration >= 6 / .floor
        .change = 0
        for .k from 0 to size (loudness#)
            selectObject: sounds [.k]
            cepstrograms [.k] = noprogress To PowerCepstrogram: .floor, .step, .maximum, .emphasis
            if .k = 0
                .own = To Matrix
                .highest = Get maximum
            else
                # Loudness itself changes only quefrency 0, from where averaging would spread it.
                Formula: ~ if row = 1 then object [analyse.own, row, col] else self fi
                .m = To Matrix
                Formula: ~ if self = object [analyse.own, row, col] then 0 else if object [analyse.own, row, col] > 1e-10 * analyse.highest then abs (10 * log10 ((self + 1e-30) / object [analyse.own, row, col])) else abs (self - object [analyse.own, row, col]) / analyse.highest fi fi
                .largest = Get maximum
                .change = max (.change, .largest)
                removeObject: .m
            endif
        endfor
        # Where no cell changes, nothing made of them does; the trend lines take Praat long.
        stable = .change <= 1e-7
        @cases: cepstrumSets$# [set]
        for .k from 0 to size (loudness#)
            removeObject: cepstrograms [.k]
        endfor
        removeObject: .own
    endif
endproc

procedure case: .subtract$, .seconds, .quefrency, .low, .high, .from, .to, .trend$, .fit$, .interpolation$
    analysis += 1
    if not stable
        for .k from 0 to size (loudness#)
            cepstrogram = cepstrograms [.k]
            @prominence: .subtract$, .seconds, .quefrency, .low, .high, .from, .to, .trend$, .fit$, .interpolation$
            selectObject: prominence.table
            .times# = Get all numbers in column: "time(s)"
            .label$ = Get column label: 2
            .slope# = Get all numbers in column: .label$
            .intercept# = Get all numbers in column: "intercept(dB)"
            .peak# = Get all numbers in column: "peak(dB)"
            .q# = Get all numbers in column: "quefrency(s)"
            .cpp# = Get all numbers in column: "cpp(dB)"
            removeObject: prominence.flat, prominence.smooth, prominence.table
            # The trend line at 0.1 and at 50 ms.
            .x1 = if .trend$ = "Straight" then 0.0001 else ln (0.0001) fi
            .x2 = if .trend$ = "Straight" then 0.05 else ln (0.05) fi
            .start# = .slope# * .x1 + .intercept#
            .end# = .slope# * .x2 + .intercept#
            if .k = 0
                .ownCpp# = .cpp#
                .low## = zero## (size (.q#), 5) + 1e300
                .high## = zero## (size (.q#), 5) - 1e300
            endif
            for .i to size (.q#)
                # A flat cepstrum has no peak.
                .place = if abs (.ownCpp# [.i]) > 1e-9 then .q# [.i] else 0 fi
                .values# = { .start# [.i], .end# [.i], .peak# [.i], .cpp# [.i], .place }
                for .j to 5
                    .low## [.i, .j] = min (.low## [.i, .j], .values# [.j])
                    .high## [.i, .j] = max (.high## [.i, .j], .values# [.j])
                endfor
            endfor
        endfor
        .changes# = zero# (size (.q#))
        for .i to size (.q#)
            for .j to 5
                if .high## [.i, .j] - .low## [.i, .j] > if .j = 5 then 1e-7 else 1e-4 fi
                    .changes# [.i] = 1
                endif
            endfor
        endfor
        .i = 1
        while .i <= size (.changes#)
            if .changes# [.i]
                selectObject: sounds [0]
                .level = Get absolute extremum: .times# [.i] - 1.5 / floors# [set], .times# [.i] + 1.5 / floors# [set], "none"
                @list: .i, 20 * log10 (.level / loudest), "0"
            endif
            .i = .i + 10
        endwhile
    endif
endproc
