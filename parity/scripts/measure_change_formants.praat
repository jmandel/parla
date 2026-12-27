# Changing the formants of a recording as in Praat's manual, "Source-filter synthesis 4": the recording at a lower
# sampling frequency, linear prediction, the inverse filter, and the filter with formants that were moved.
form: "Measure change formants"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include write_sound.praat

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    d = Get total duration
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    @chain: "manual", 5500, 10, 0.025, 0.005
    @chain: "other", 4500, 14, 0.03, 0.01
    removeObject: sound
endfor

procedure chain: .set$, .ceiling, .order, .window, .step
    selectObject: sound
    .low = Resample: 2 * .ceiling, 50
    .lpc = noprogress To LPC (burg): .order, .window, .step, 50
    selectObject: .low
    .formant = noprogress To Formant (burg): .step, 5, .ceiling, .window, 50
    .grid = Down to FormantGrid
    # Praat would leave the second channel as it is, so each channel goes through the filter by itself.
    selectObject: .low
    .channels = Get number of channels
    for .i to .channels
        selectObject: .low
        .channel = Extract one channel: .i
        plusObject: .lpc
        .source [.i] = Filter (inverse)
        removeObject: .channel
    endfor
    selectObject: .source [1]
    for .i from 2 to .channels
        plusObject: .source [.i]
    endfor
    if .channels > 1
        .source = Combine to stereo
        for .i to .channels
            removeObject: .source [.i]
        endfor
    else
        .source = .source [1]
    endif
    selectObject: .source
    Copy: "source"
    @writeSound: .set$ + " source"
    selectObject: .source, .grid
    .same = Filter (no scale)
    .n = Get number of samples
    selectObject: .low
    .power = Get power: 0, 0
    Formula: "self - object [.same]"
    .error = Get power: 0, 0
    selectObject: .same
    @writeSound: .set$ + " unchanged"
    if .power > 0
        appendInfoLine: name$, " ", .set$, ": the unchanged grid gives the recording back with a difference ", fixed$ (10 * log10 (.power / .error), 1), " dB below it"
    endif
    selectObject: .grid
    Formula (frequencies): "if row = 1 then self + 100 else if row = 2 then self * 1.1 else self fi fi"
    selectObject: .source, .grid
    Filter (no scale)
    @writeSound: .set$ + " moved"
    selectObject: .source, .grid
    Filter
    @writeSound: .set$ + " moved scaled"
    removeObject: .low, .lpc, .formant, .grid, .source
endproc
