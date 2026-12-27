# Creates parity/textgrids: the same annotations in every text format and encoding that Praat writes.
# The results are committed. Run: praat --FULL-TRUST --run make_textgrids.praat <output folder>
form: "Make TextGrids"
    sentence: "Folder", "../textgrids"
endform

g = Create TextGrid: 0, 2.5, "words ""odd"" points empty", "points"
Insert boundary: 1, 0.1
Insert boundary: 1, 1/3
Insert boundary: 1, 0.1 + 0.2 + 1
Insert boundary: 1, 2.00001e-5
Set interval text: 1, 2, "She said ""hé"" ! no <comment>"
Set interval text: 1, 3, "ʃæ 😀 -12"
Set interval text: 1, 4, " a" + newline$ + "b" + tab$ + "c "
Set interval text: 2, 1, """"
Insert point: 3, 0.7, "x"
Insert point: 3, 2.5, "H*"
Insert point: 3, 1/7, ""
@save: "mixed"
removeObject: g

g = Create TextGrid: -1.5, 1e-6, "only", "only"
@save: "no_points"
removeObject: g

g = Create TextGrid: 0, 1e18, "a", ""
Insert boundary: 1, 123456789012345680
Insert boundary: 1, 1e10/3
@save: "large"
removeObject: g

procedure save: .name$
    Text writing preferences: "UTF-8"
    Save as text file: folder$ + "/" + .name$ + ".TextGrid"
    Save as short text file: folder$ + "/" + .name$ + "_short.TextGrid"
    Save as chronological text file: folder$ + "/" + .name$ + "_chronological.TextGrid"
    Text writing preferences: "UTF-16"
    Save as text file: folder$ + "/" + .name$ + "_utf16.TextGrid"
    Save as binary file: folder$ + "/" + .name$ + "_binary.TextGrid"
    Text writing preferences: "UTF-8"
endproc
