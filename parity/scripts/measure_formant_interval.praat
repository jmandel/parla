# The best formant ceiling for a stretch. See formant_interval.praat.
form: "Measure formant interval"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include formant_interval.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @formant_interval: sound
    removeObject: sound
endfor
