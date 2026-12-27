# Praat's own Align interval on a list of recordings.
# list: a tab-separated file with a header, columns file and text. Writes one line per interval: file, tier, label, start, end
form: "Align"
    infile: "List", ""
    folder: "Folder", ""
endform
list = Read Table from tab-separated file: list$
n = Get number of rows
for i to n
    selectObject: list
    file$ = Get value: i, "file"
    text$ = Get value: i, "text"
    s = Read from file: folder$ + "/" + file$
    t = To TextGrid: "text", ""
    Set interval text: 1, 1, text$
    selectObject: s, t
    nocheck Align interval: 1, 1, "English (America)", "yes", "yes"
    selectObject: t
    tiers = Get number of tiers
    for k from 2 to tiers
        name$ = Get tier name: k
        m = Get number of intervals: k
        for j to m
            label$ = Get label of interval: k, j
            if label$ <> ""
                a = Get start time of interval: k, j
                b = Get end time of interval: k, j
                appendInfoLine: file$, tab$, name$, tab$, label$, tab$, fixed$ (a, 4), tab$, fixed$ (b, 4)
            endif
        endfor
    endfor
    removeObject: s, t
endfor
