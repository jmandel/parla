# Praat reads the TextGrids that praatrs wrote (parity/textgrids/from_praatrs) and saves them again.
form: "Measure"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/textgrids"
endform
Text writing preferences: "UTF-8"
folder$ = audio$ + "/../textgrids/from_praatrs/"
files$# = fileNames$# (folder$ + "*.TextGrid")
for i to size (files$#)
    g = Read from file: folder$ + files$# [i]
    Save as text file: output$ + "/" + files$# [i]
    removeObject: g
endfor
