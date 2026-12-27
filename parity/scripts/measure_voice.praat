# Pulses from Praat's own Pitch, and everything in the voice report, for several time ranges.
# Each value is taken from the query command that computes it, at full precision; the voice report
# itself, which rounds, gives only the counts and the durations of the voice breaks.
form: "Measure voice"
    sentence: "Audio", ""
    sentence: "Out", ""
endform

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    duration = Get total duration
    @measure: "standard", 75, 600, 1.3, 1.6, 0.03, 0.45
    @measure: "filtered", 50, 800, 1.3, 1.6, 0.09, 0.50
    @measure: "loose", 60, 300, 1.6, 2.5, 0.01, 0.60
    @measure: "recommended", 75, 600, 1.3, 1.6, 0.03, 0.45
    removeObject: sound
endfor

procedure measure: .set$, .floor, .ceiling, .periodFactor, .amplitudeFactor, .silence, .voicing
    selectObject: sound
    if .set$ = "standard"
        pitch = noprogress To Pitch (raw autocorrelation): 0, .floor, .ceiling, 15, "no", .silence, .voicing, 0.01, 0.35, 0.14
    elsif .set$ = "filtered"
        pitch = noprogress To Pitch (filtered autocorrelation): 0, .floor, .ceiling, 15, "no", 0.03, .silence, .voicing, 0.055, 0.35, 0.14
    elsif .set$ = "recommended"
        pitch = noprogress To Pitch (raw cross-correlation): 0, .floor, .ceiling, 15, "no", .silence, .voicing, 0.01, 0.35, 0.14
    else
        pitch = noprogress To Pitch (raw cross-correlation): 0.013, .floor, .ceiling, 4, "no", 0.03, 0.45, 0.01, 0.35, 0.14
    endif
    .base$ = out$ + "/" + name$ + "." + .set$
    if .set$ <> "recommended"
        Save as short text file: .base$ + ".Pitch"
    endif
    selectObject: sound, pitch
    pulses = noprogress To PointProcess (cc)
    Save as short text file: .base$ + ".PointProcess"

    # Pitch objects whose "frequencies" are the strengths of the voiced frames in three units.
    # A frequency must be positive, hence 1000 is added to the decibels.
    selectObject: pitch
    .table = Tabulate candidates
    @strengthPitch: 1
    @strengthPitch: 2
    @strengthPitch: 3
    removeObject: .table

    .txt$ = .base$ + ".txt"
    writeFileLine: .txt$, "settings", tab$, .floor, tab$, .ceiling, tab$, .periodFactor, tab$, .amplitudeFactor, tab$, .silence, tab$, .voicing
    @range: 0, 0
    @range: 0.3 * duration, 0.7 * duration
    @range: 0.42 * duration, 0.42 * duration + 0.025
    @range: 0.55 * duration, 0.65 * duration
    @range: 0, 0.021
    removeObject: pitch, pulses, strengthPitch.pitch# [1], strengthPitch.pitch# [2], strengthPitch.pitch# [3]
endproc

procedure strengthPitch: .unit
    if .unit = 1
        .pitch# = zero# (3)
    endif
    selectObject: pitch
    .n = Get number of frames
    .f# = zero# (.n)
    for .i to .n
        .value = Get value in frame: .i, "Hertz"
        .f# [.i] = if .value = undefined then 0 else 1 fi
    endfor
    selectObject: measure.table
    .rows = Get number of rows
    .last = 0
    for .row to .rows
        .frame = Get value: .row, "frame"
        if .frame <> .last
            # The first candidate is the chosen one.
            .last = .frame
            if .f# [.frame] = 1
                .r = Get value: .row, "strength"
                if .unit = 1
                    .f# [.frame] = .r
                elsif .unit = 2
                    .f# [.frame] = if .r <= 1e-15 then 1e15 else if .r > 1 - 1e-15 then 1e-15 else (1 - .r) / .r fi fi
                else
                    .f# [.frame] = 1000 + if .r <= 1e-15 then -150 else if .r > 1 - 1e-15 then 150 else 10 * log10 (.r / (1 - .r)) fi fi
                endif
            endif
        endif
    endfor
    selectObject: pitch
    .xmin = Get start time
    .xmax = Get end time
    .dx = Get time step
    .x1 = Get time from frame number: 1
    .file$ = out$ + "/strength.tmp"
    writeFileLine: .file$, "File type = ""ooTextFile""", newline$, "Object class = ""Pitch 1""", newline$
    appendFileLine: .file$, .xmin, newline$, .xmax, newline$, .n, newline$, .dx, newline$, .x1, newline$, 1e18, newline$, 1
    for .i to .n
        appendFileLine: .file$, 1, newline$, 1, newline$, .f# [.i], newline$, 1
    endfor
    .pitch# [.unit] = Read from file: .file$
    deleteFile: .file$
endproc

procedure say: .key$, .value
    appendFileLine: measure.txt$, .key$, tab$, .value
endproc

procedure range: .from, .to
    .shortest = 0.8 / measure.ceiling
    .longest = 1.25 / measure.floor
    .factor = measure.periodFactor
    .maxAmp = measure.amplitudeFactor
    appendFileLine: measure.txt$, "range", tab$, .from, tab$, .to
    selectObject: pitch
    .x = Get quantile: .from, .to, 0.5, "Hertz"
    @say: "median_pitch", .x
    .x = Get mean: .from, .to, "Hertz"
    @say: "mean_pitch", .x
    .x = Get standard deviation: .from, .to, "Hertz"
    @say: "sd_pitch", .x
    .x = Get minimum: .from, .to, "Hertz", "parabolic"
    @say: "min_pitch", .x
    .x = Get maximum: .from, .to, "Hertz", "parabolic"
    @say: "max_pitch", .x
    .key$ [1] = "mean_autocorrelation"
    .key$ [2] = "mean_nhr"
    .key$ [3] = "mean_hnr_db"
    for .unit to 3
        selectObject: strengthPitch.pitch# [.unit]
        .x = Get mean: .from, .to, "Hertz"
        @say: .key$ [.unit], if .unit = 3 then .x - 1000 else .x fi
    endfor
    selectObject: pulses
    .x = Get number of periods: .from, .to, .shortest, .longest, .factor
    @say: "periods", .x
    .x = Get mean period: .from, .to, .shortest, .longest, .factor
    @say: "mean_period", .x
    .x = Get stdev period: .from, .to, .shortest, .longest, .factor
    @say: "sd_period", .x
    .x = Get jitter (local): .from, .to, .shortest, .longest, .factor
    @say: "jitter_local", .x
    .x = Get jitter (local, absolute): .from, .to, .shortest, .longest, .factor
    @say: "jitter_local_absolute", .x
    .x = Get jitter (rap): .from, .to, .shortest, .longest, .factor
    @say: "jitter_rap", .x
    .x = Get jitter (ppq5): .from, .to, .shortest, .longest, .factor
    @say: "jitter_ppq5", .x
    .x = Get jitter (ddp): .from, .to, .shortest, .longest, .factor
    @say: "jitter_ddp", .x
    selectObject: sound, pulses
    .x = Get shimmer (local): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_local", .x
    .x = Get shimmer (local_dB): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_local_db", .x
    .x = Get shimmer (apq3): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_apq3", .x
    .x = Get shimmer (apq5): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_apq5", .x
    .x = Get shimmer (apq11): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_apq11", .x
    .x = Get shimmer (dda): .from, .to, .shortest, .longest, .factor, .maxAmp
    @say: "shimmer_dda", .x

    # An H1minusH2Tier has no commands for its mean, but a PitchTier has, and the files are alike.
    .tier = To H1minusH2Tier: .from, .to, .shortest, .longest, .factor
    .file$ = out$ + "/h1h2.tmp"
    Save as short text file: .file$
    .text$ = readFile$: .file$
    writeFile: .file$, replace$ (.text$, "H1minusH2Tier", "PitchTier", 1)
    .copy = Read from file: .file$
    deleteFile: .file$
    .x = Get mean (points): .from, .to
    @say: "h1_minus_h2_points", .x
    .x = Get mean (curve): .from, .to
    @say: "h1_minus_h2_curve", .x
    removeObject: .tier, .copy

    selectObject: sound, pitch, pulses
    .report$ = Voice report: .from, .to, measure.floor, measure.ceiling, .factor, .maxAmp, measure.silence, measure.voicing
    .x = extractNumber (.report$, "Number of pulses: ")
    @say: "pulses", .x
    .x = extractNumber (.report$, "Number of voice breaks: ")
    @say: "voice_breaks", .x
    .line$ = extractLine$ (.report$, "Fraction of locally unvoiced frames: ")
    .unvoiced = extractNumber (.line$, "(")
    .frames = extractNumber (.line$, " / ")
    @say: "unvoiced_fraction", if .frames = 0 then undefined else .unvoiced / .frames fi
    # Printed with 6 decimals.
    .line$ = extractLine$ (.report$, "Degree of voice breaks: ")
    .broken = extractNumber (.line$, "(")
    .total = extractNumber (.line$, " / ")
    @say: "broken_seconds", if .total = 0 then undefined else .broken fi
endproc
