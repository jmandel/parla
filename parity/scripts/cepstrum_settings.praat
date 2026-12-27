# Included by measure_cepstrum.praat and measure_arbitrary_cepstrum.praat.
cepstrumSets$# = { "standard", "fine" }
floors# = { 60, 100 }
cepstrumSteps# = { 0.002, 0.005 }
maxima# = { 5000, 8000 }
emphases# = { 50, 100 }

# Of all cells, in order of frame and then quefrency, one in this many is compared.
procedure stride: .cells
    .stride = 1009
    while .cells / .stride > 700
        .stride = .stride + 1010
    endwhile
endproc

# The kinds of averaging and trend line for a cepstrogram. The including script says what to do with each, in "case".
procedure cases: .set$
    #  subtract, seconds, quefrency, pitch range, trend range, trend, fit
    @case: "yes", 0.02, 0.0005, 60, 330, 0.001, 0, "Straight", "Robust slow", "parabolic"
    @case: "yes", 0.02, 0.0005, 60, 330, 0.001, 0.03, "Straight", "Least squares", "parabolic"
    @case: "yes", 0.02, 0.0005, 60, 330, 0.001, 0, "Straight", "Robust", "parabolic"
    @case: "yes", 0.02, 0.0005, 60, 330, 0.001, 0, "Exponential decay", "Robust (Siegel)", "parabolic"
    if .set$ = "standard"
        @case: "no", 0.02, 0.0005, 60, 330, 0.001, 0.03, "Exponential decay", "Robust slow", "parabolic"
        @case: "no", 0.013, 0.001, 75, 600, 0.003, 0.025, "Exponential decay", "Least squares", "parabolic"
    else
        # Without smoothing, many points are exactly on the trend line.
        @case: "yes", 0, 0, 60, 330, 0.001, 0, "Straight", "Robust slow", "parabolic"
        @case: "yes", 0.05, 0, 100, 400, 0.002, 0.02, "Exponential decay", "Robust slow", "parabolic"
    endif
endproc

fits$# = { "Robust", "Least squares", "Robust slow", "Robust (Siegel)" }
interpolations$# = { "none", "parabolic", "cubic", "sinc70", "sinc700" }

# The peak in every frame of `cepstrogram`: leaves .table, and the mean of its last column in .cpps.
#
# "Robust slow" is Theil's median of all slopes. In Praat 7.0.04, "Get CPPS", "Subtract trend" and
# "To Table (CPP values)" sometimes fail to find that median: after 20 tries, `getKth_TheilSen` in
# dwsys/SlopeSelector.cpp returns without having set the slope, which then has whatever value was in
# memory, typically around 3e-310. That happens in some percent of the frames, not the same ones each
# time, so that "Get CPPS" itself varies by up to 1.4 dB from run to run. The slopes are therefore asked
# for one frame at a time, until Praat gives the same, possible answer twice. With the three other fit methods, "Get CPPS"
# gives the same value every time, and that value is used.
procedure prominence: .subtract$, .seconds, .quefrency, .low, .high, .from, .to, .trend$, .fit$, .interpolation$
    selectObject: cepstrogram
    if .fit$ <> "Robust slow"
        .cpps = Get CPPS: .subtract$, .seconds, .quefrency, .low, .high, 0.05, .interpolation$, .from, .to, .trend$, .fit$
    endif
    selectObject: cepstrogram
    if .subtract$ = "no"
        .flat = Copy: "flat"
    elsif .fit$ <> "Robust slow"
        .flat = Subtract trend: .from, .to, .trend$, .fit$
    else
        @robustTrends: cepstrogram, .from, .to, .trend$
        selectObject: cepstrogram
        .flat = Copy: "flat"
        # As in structPowerCepstrumWorkspace :: subtractTrend.
        if .trend$ = "Straight"
            Formula: ~ exp (max (0, 10 * log10 (self + 1e-30) - (robustTrends.slope# [col] * y + robustTrends.intercept# [col])) * ln (10) / 10)
        else
            Formula: ~ exp (max (0, 10 * log10 (self + 1e-30) - (robustTrends.slope# [col] * ln (if row = 1 then 0.5 * dy else y fi) + robustTrends.intercept# [col])) * ln (10) / 10)
        endif
    endif
    selectObject: .flat
    .smooth = Smooth: .seconds, .quefrency
    if .fit$ = "Robust slow"
        @robustTrends: .smooth, .from, .to, .trend$
    endif
    @peaks: .smooth, .low, .high, .from, .to, .trend$, .fit$, .interpolation$
    .table = peaks.table
    if .fit$ = "Robust slow"
        .cpps = peaks.cpps
    endif
endproc

# The peaks in a smoothed cepstrogram; if they are for "Robust slow", with the trend lines that robustTrends found.
procedure peaks: .smooth, .low, .high, .from, .to, .trend$, .fit$, .interpolation$
    selectObject: .smooth
    .table = To Table (CPP values): .low, .high, 0.05, .interpolation$, .from, .to, .trend$, .fit$
    if .fit$ = "Robust slow"
        # The heights and places of the peaks do not depend on the trend line.
        selectObject: .table
        .rows = Get number of rows
        .cpps = 0
        for .row to .rows
            .slope = robustTrends.slope# [.row]
            .intercept = robustTrends.intercept# [.row]
            .peak = Get value: .row, "peak(dB)"
            .q = Get value: .row, "quefrency(s)"
            .cpp = .peak - (.slope * if .trend$ = "Straight" then .q else ln (.q) fi + .intercept)
            .label$ = Get column label: 2
            Set numeric value: .row, .label$, .slope
            Set numeric value: .row, "intercept(dB)", .intercept
            Set numeric value: .row, "cpp(dB)", .cpp
            .cpps = .cpps + .cpp
        endfor
        .cpps = .cpps / .rows
    endif
endproc

procedure robustTrends: .cepstrogram, .from, .to, .trend$
    selectObject: .cepstrogram
    .n = Get number of frames
    .slope# = zero# (.n)
    .intercept# = zero# (.n)
    for .i to .n
        selectObject: .cepstrogram
        .time = Get time from frame number: .i
        .slice = To PowerCepstrum (slice): .time
        .tries = 0
        repeat
            .tries = .tries + 1
            .slope = Get trend line slope: .from, .to, .trend$, "Robust slow"
            .again = Get trend line slope: .from, .to, .trend$, "Robust slow"
        until .slope = .again and (.slope = 0 or abs (.slope) > 1e-300) or .tries = 100
        if .tries = 100
            exitScript: "No reliable slope in frame ", .i
        endif
        # The intercept command finds the slope anew, so take the median here, as `getIntercept` does.
        .matrix = To Matrix
        .z# = Get all values in row: 1
        .dq = Get column distance
        removeObject: .slice, .matrix
        if .from >= .to
            .first = 2
            .last = size (.z#)
        else
            .first = max (2, 1 + ceiling (.from / .dq))
            .last = min (size (.z#), 1 + floor (.to / .dq))
        endif
        .y# = zero# (.last - .first + 1)
        if .trend$ = "Straight"
            .y# ~ 10 * log10 (.z# [.first + col - 1] + 1e-30) - .slope * (.first + col - 2) * .dq
        else
            .y# ~ 10 * log10 (.z# [.first + col - 1] + 1e-30) - .slope * ln ((.first + col - 2) * .dq)
        endif
        .y# = sort# (.y#)
        .half = size (.y#) / 2
        .slope# [.i] = .slope
        .intercept# [.i] = 0.5 * (.y# [ceiling (.half)] + .y# [floor (.half) + 1])
    endfor
endproc
