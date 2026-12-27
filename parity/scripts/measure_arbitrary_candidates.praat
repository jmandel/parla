# Frames whose pitch is arbitrary in Praat, for the analyses of measure_candidates.praat. See arbitrary_frames.praat.
form: "List arbitrary pitch"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_candidates"
endform
include arbitrary_frames.praat
include arbitrary_pitch.praat
include to_pitch.praat
include candidates_settings.praat
allCandidates = 1

files$# = { "sentence_female", "praat_test", "voice_creaky", "stereo_offset" }
for ifile to size (files$#)
    out$ = output$ + "/" + files$# [ifile] + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [ifile] + ".wav"
    @everyAnalysis
    @close
endfor
