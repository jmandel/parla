# Align interval for all cases in align_cases.tsv, twice, one after the other in one Praat: eSpeak goes on from where it
# was, so the second time some boundaries differ. Only words and phones; other steps are in measure_align.praat.
form: "Measure"
	sentence: "Audio", ""
	sentence: "Output", ""
endform
rounds = 1
# For more cases than those in the repository.
cases$ = environment$ ("PARLA_ALIGN_CASES")
if cases$ = ""
	cases$ = "align_cases.tsv"
	rounds = 2
endif
out$ = output$ + "/sequence.txt"
writeFile: out$, ""
cases = Read Strings from raw text file: cases$
n = Get number of strings
for round to rounds
	for case from 2 to n
		selectObject: cases
		line$ = Get string: case
		field$# = splitBy$# (line$, tab$)
		if field$# [2] <> "pauses"
			@align
		endif
	endfor
endfor

procedure align
	.sound = Read from file: "../../" + field$# [2]
	.start = number (field$# [3])
	.end = number (field$# [4])
	.duration = Get total duration
	if .end = 0
		.end = .duration
	endif
	.grid = To TextGrid: "text", ""
	.interval = 1
	if .start > 0
		Insert boundary: 1, .start
		.interval = 2
	endif
	if .end < .duration
		Insert boundary: 1, .end
	endif
	Set interval text: 1, .interval, replace$ (field$# [6], "\n", newline$, 0)
	selectObject: .sound, .grid
	nocheck Align interval: 1, .interval, field$# [5], "yes", "yes"
	selectObject: .grid
	tiers = Get number of tiers
	appendFileLine: out$, "case", tab$, field$# [1], tab$, .start, tab$, .end, tab$, tiers
	if tiers > 1
		for tier from 2 to 3
			.n = Get number of intervals: tier
			for i to .n
				t2 = Get end time of interval: tier, i
				label$ = Get label of interval: tier, i
				appendFileLine: out$, tier, tab$, t2, tab$, replace$ (label$, newline$, "\n", 0)
			endfor
		endfor
	endif
	removeObject: .sound, .grid
endproc
