# Every pitch candidate, not only the chosen one, for some recordings; by the four methods with standard and other settings.
# The format is described in pitch_analysis.praat.
form: "Measure pitch candidates"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/candidates"
endform
include to_pitch.praat
include pitch_analysis.praat
include candidates_settings.praat
allCandidates = 1

files$# = { "sentence_female", "praat_test", "voice_creaky", "stereo_offset" }
for ifile to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [ifile] + ".wav"
    out$ = output$ + "/" + files$# [ifile] + ".txt"
    writeFile: out$, ""
    @everyAnalysis
    removeObject: sound
endfor
