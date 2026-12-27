# Frames whose pitch is arbitrary in Praat, for the analyses of measure_pitch.praat. See arbitrary_frames.praat.
form: "List arbitrary pitch"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_pitch"
endform
include arbitrary_frames.praat
include arbitrary_pitch.praat
include to_pitch.praat
include pitch_settings.praat
allCandidates = 0

files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    out$ = output$ + "/" + files$# [ifile] - ".wav" + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [ifile]
    @everyAnalysis
    @close
endfor
