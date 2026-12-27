# Bark and mel spectrograms, MFCC and cochleagrams. Some frames of each; of the narrow bands of a cochleagram every
# seventh.
form: "Measure auditory"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    @bands: "Bark", 0.015, 0.005, 1, 1, 0
    @bands: "Bark", 0.03, 0.013, 2.5, 0.37, 17
    @bands: "Bark", 0.006, 0.002, 0.5, 2, 40
    @bands: "Mel", 0.015, 0.005, 100, 100, 0
    @bands: "Mel", 0.025, 0.01, 150, 57.3, 2400
    @bands: "Mel", 0.007, 0.003, 300, 100, 250
    @mfcc: 12, 0.015, 0.005, 100, 100, 0
    @mfcc: 24, 0.025, 0.01, 60, 73, 2500
    @cochleagram: 0.01, 0.1, 0.03, 0.03
    @cochleagram: 0.005, 0.5, 0.02, 0
    @cochleagram: 0.02, 0.23, 0.045, 0.1
    removeObject: sound
endfor

procedure bands: .kind$, .window, .step, .first, .spacing, .highest
    selectObject: sound
    result = undefined
    if .kind$ = "Bark"
        result = nocheck noprogress To BarkSpectrogram: .window, .step, .first, .spacing, .highest
    else
        result = nocheck noprogress To MelSpectrogram: .window, .step, .first, .spacing, .highest
    endif
    if result <> undefined
        .matrix = To Matrix: "no"
        removeObject: result
        result = .matrix
    endif
    @values: .kind$ + tab$ + string$ (.window) + tab$ + string$ (.step) + tab$ + string$ (.first) + tab$ + string$ (.spacing) + tab$ + string$ (.highest), 1
endproc

procedure cochleagram: .step, .resolution, .window, .masking
    selectObject: sound
    result = undefined
    result = nocheck noprogress To Cochleagram: .step, .resolution, .window, .masking
    if result <> undefined
        .matrix = To Matrix
        removeObject: result
        result = .matrix
    endif
    @values: "Cochleagram" + tab$ + string$ (.step) + tab$ + string$ (.resolution) + tab$ + string$ (.window) + tab$ + string$ (.masking), 7
endproc

# Of the matrix, which is removed.
procedure values: .what$, .every
    if result = undefined
        appendFileLine: txt$, "refused ", .what$
    else
        selectObject: result
        .frames = Get number of columns
        .bands = Get number of rows
        .t1 = Get x of column: 1
        .y1 = Get y of row: 1
        .y2 = Get highest y
        appendFileLine: txt$, .what$, tab$, .frames, tab$, .bands, tab$, .t1, tab$, .y1, tab$, .y2
        for .k from 0 to 8
            .column = 1 + floor ((.frames - 1) * .k / 8)
            .line$ = "frame" + tab$ + string$ (.column - 1) + tab$ + string$ (.every)
            .row = 1
            while .row <= .bands
                .value = Get value in cell: .row, .column
                .line$ = .line$ + tab$ + string$ (.value)
                .row += .every
            endwhile
            appendFileLine: txt$, .line$
        endfor
        removeObject: result
    endif
endproc

procedure mfcc: .n, .window, .step, .first, .spacing, .highest
    selectObject: sound
    .mfcc = undefined
    .mfcc = nocheck noprogress To MFCC: .n, .window, .step, .first, .spacing, .highest
    .what$ = "MFCC" + tab$ + string$ (.n) + tab$ + string$ (.window) + tab$ + string$ (.step) + tab$ + string$ (.first) + tab$ + string$ (.spacing) + tab$ + string$ (.highest)
    if .mfcc = undefined
        appendFileLine: txt$, "refused ", .what$
    else
        .frames = Get number of frames
        .t1 = Get time from frame number: 1
        .found = Get number of coefficients: 1
        appendFileLine: txt$, .what$, tab$, .frames, tab$, .found, tab$, .t1
        for .k from 0 to 8
            .frame = 1 + floor ((.frames - 1) * .k / 8)
            .c0 = Get c0 value in frame: .frame
            .line$ = "frame" + tab$ + string$ (.frame - 1) + tab$ + "1" + tab$ + string$ (.c0)
            for .i to .found
                .value = Get value in frame: .frame, .i
                .line$ = .line$ + tab$ + string$ (.value)
            endfor
            appendFileLine: txt$, .line$
        endfor
        removeObject: .mfcc
    endif
endproc
