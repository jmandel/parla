# Frames whose formants are arbitrary in Praat, for the analyses of measure_formant.praat. See arbitrary_frames.praat.
form: "List arbitrary formants"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/arbitrary_formant"
endform
include arbitrary_frames.praat
include formant_settings.praat

files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: out$
    @open: audio$ + "/" + files$# [file]
    rate = Get sampling frequency
    for setting to size (steps#)
        ceiling = if ceilings# [setting] = -1 then rate else ceilings# [setting] fi
        @formants: steps# [setting], formants# [setting], ceiling, windows# [setting], emphases# [setting]
    endfor
    @close
endfor
