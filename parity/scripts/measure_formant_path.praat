# FormantPath: formants with several ceilings, and the path through them. See formant_path.praat.
form: "Measure formant path"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include formant_path.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [file]
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @formant_path: sound
    removeObject: sound
endfor
