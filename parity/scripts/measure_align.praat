# Align interval for the cases in align_cases.tsv: words, phones, and what the steps in between give; the synthesised
# speech is saved too. Then all cases again in one Praat, one after the other: "sequence.txt".
form: "Measure"
	sentence: "Audio", ""
	sentence: "Output", ""
endform
praat$ = environment$ ("PRAAT")
cases = Read Strings from raw text file: "align_cases.tsv"
n = Get number of strings
for case to n - 1
	for part to 2
		part$ = if part = 1 then "align" else "steps" fi
		# Praat refuses some cases, or their silence.
		runSystem_nocheck: "'", praat$, "' --FULL-TRUST --no-pref-files --no-plugins --run align_case.praat ", case, " ", part$, " '", output$, "'"
	endfor
endfor
