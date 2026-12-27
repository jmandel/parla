# Parts of TextGrids, and parts put together again: what a cut and a paste do to annotation.
# File names: name, number of the pair of times, and "part", "cut" (what remains without the part) or "paste" (that part in
# the place of the last pair). The times are in name.txt.
form: "Measure"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/textgrid_parts"
endform
Text writing preferences: "UTF-8"
files$ [1] = audio$ + "/../textgrids/mixed.TextGrid"
files$ [2] = audio$ + "/../../web/samples/sentence_woman.TextGrid"
names$# = { "mixed", "sentence" }
from# = { 0.1, 0.05, 0.4, 0.33333333, 0.71 }
to# = { 1.3, 0.21, 0.9, 2.1, 0.99 }
for file to 2
    g = Read from file: files$ [file]
    end = Get end time
    out$ = output$ + "/" + names$# [file]
    writeFile: out$ + ".txt"
    last = size (from#)
    for i to last
        a = from# [i]
        b = to# [i]
        appendFileLine: out$ + ".txt", i, tab$, a, tab$, b
        selectObject: g
        first = Extract part: 0, a, "no"
        selectObject: g
        part = Extract part: a, b, "no"
        Save as text file: out$ + "_" + string$ (i) + "_part.TextGrid"
        selectObject: g
        rest = Extract part: b, end, "no"
        selectObject: first, rest
        joined = Concatenate
        Save as text file: out$ + "_" + string$ (i) + "_cut.TextGrid"
        # Praat joins in the order of the list, so everything is made again in that order.
        selectObject: g
        one = Extract part: 0, from# [last], "no"
        selectObject: part
        two = Copy: "two"
        selectObject: g
        three = Extract part: to# [last], end, "no"
        selectObject: one, two, three
        pasted = Concatenate
        Save as text file: out$ + "_" + string$ (i) + "_paste.TextGrid"
        removeObject: first, part, rest, joined, one, two, three, pasted
    endfor
    removeObject: g
endfor
