# CPPS (dB) of every WAV file in a folder: one line per file
form: "CPPS"
    folder: "Folder", ""
endform
files = Create Strings as file list: "files", folder$ + "/*.wav"
n = Get number of strings
for i to n
    selectObject: files
    name$ = Get string: i
    s = Read from file: folder$ + "/" + name$
    c = To PowerCepstrogram: 60, 0.01, 5000, 50
    x = Get CPPS: "yes", 0.02, 0.0005, 60, 330, 0.05, "parabolic", 0.001, 0.05, "Exponential decay", "Robust"
    appendInfoLine: name$, tab$, fixed$ (x, 2)
    removeObject: s, c
endfor
