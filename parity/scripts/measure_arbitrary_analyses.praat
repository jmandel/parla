# Frames whose formants are arbitrary in Praat, for the three sets of measure_analyses.praat. See arbitrary_frames.praat.
form: "List arbitrary formants of the measurements"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_analyses"
endform
include arbitrary_frames.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [file]
    @formants: 0, 5, 5500, 0.025, 50
    @formants: 0.01, 4.5, 5000, 0.03, 60
    @formants: 0.005, 3, 3500, 0.02, 100
    @close
endfor
