# Cells of the cepstrograms that are arbitrary in Praat, for the analyses of measure_cepstrum.praat. See arbitrary_frames.praat.
form: "List arbitrary cepstrum"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_cepstrum"
endform
include arbitrary_frames.praat
include cepstrum_settings.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [file]
    for set to size (floors#)
        @cepstrogram: floors# [set], cepstrumSteps# [set], maxima# [set], emphases# [set]
    endfor
    @close
endfor
