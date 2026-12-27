# Pitch of every recording by the four methods, each with standard settings and two others: the chosen candidates.
# The format is described in pitch_analysis.praat.
form: "Measure pitch"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/pitch"
endform
include to_pitch.praat
include pitch_analysis.praat
include pitch_settings.praat
allCandidates = 0

files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [ifile]
    out$ = output$ + "/" + files$# [ifile] - ".wav" + ".txt"
    writeFile: out$, ""
    @everyAnalysis
    removeObject: sound
endfor
