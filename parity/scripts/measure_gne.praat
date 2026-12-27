# Glottal-to-noise excitation ratio: the maximum of the matrix. Of one channel, because of a stereo sound Praat
# flattens only the first and mixes it with the other as it is.
form: "Measure gne"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    stereo = Read from file: audio$ + "/" + files$# [ifile]
    d = Get total duration
    sound = Convert to mono
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    @range: 0, d
    @range: 0.21 * d, 0.68 * d
    removeObject: sound, stereo
endfor

procedure range: .from, .to
    selectObject: sound
    part = Extract part: .from, .to, "rectangular", 1, "no"
    @gne: 500, 4500, 1000, 80
    @gne: 1000, 4000, 2000, 300
    @gne: 300, 5200, 777, 143.5
    @gne: 500, 600, 1000, 80
    removeObject: part
endproc

procedure gne: .low, .high, .bandwidth, .step
    selectObject: part
    .matrix = nocheck noprogress To Harmonicity (gne): .low, .high, .bandwidth, .step
    .value = undefined
    if .matrix <> undefined
        .value = Get maximum
        removeObject: .matrix
    endif
    appendFileLine: txt$, "gne", tab$, range.from, tab$, range.to, tab$, .low, tab$, .high, tab$, .bandwidth, tab$, .step, tab$, .value
endproc
