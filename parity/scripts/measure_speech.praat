# What eSpeak NG in Praat gives for the texts in speech_cases.tsv: a digest of the samples, and the events.
# All in one run, because eSpeak goes on from where it was after the text before.
form: "Measure"
	text: "folder", "audio"
	text: "out", "expected"
endform
# For more cases than those in the repository.
cases$ = environment$ ("PARLA_SPEECH_CASES")
if cases$ = ""
	cases$ = "speech_cases.tsv"
endif
output$ = out$ + "/speech.txt"
writeFile: output$, ""
# This makes "To Sound" give eSpeak's events as well.
Debug: "no", -2
cases = Read Strings from raw text file: cases$
n = Get number of strings
for case from 2 to n
	selectObject: cases
	line$ = Get string: case
	field$# = splitBy$# (line$, tab$)
	synthesiser = Create SpeechSynthesizer: field$# [1], field$# [2]
	Set text input settings: field$# [3], "Kirshenbaum_espeak"
	Speech output settings: 22050, number (field$# [4]), number (field$# [5]), number (field$# [6]), number (field$# [7]), field$# [8]
	text$ = replace$ (field$# [9], "\n", newline$, 0)
	To Sound: text$, "yes"
	sound = selected ("Sound")
	events = selected ("Table")
	grid = selected ("TextGrid")
	selectObject: sound
	samples = Get number of samples
	matrix = Down to Matrix
	Formula: "round (self * 32768)"
	sum = Get sum
	Formula: "self * (col mod 8191)"
	weighted = Get sum
	appendFileLine: output$, "case ", case - 1, " ", samples, " ", string$ (sum), " ", string$ (weighted)
	selectObject: events
	rows = Get number of rows
	for row to rows
		type = Get value: row, "type"
		position = Get value: row, "t-pos"
		sample = Get value: row, "sample"
		ms = Get value: row, "a-pos"
		id$ = Get value: row, "id"
		if type <> 7
			id$ = ""
		endif
		appendFileLine: output$, "e ", type, " ", position, " ", ms, " ", sample, " ", id$
	endfor
	selectObject: grid
	for tier from 2 to 4
		intervals = Get number of intervals: tier
		for interval to intervals
			end = Get end time of interval: tier, interval
			label$ = ""
			if tier > 2
				label$ = Get label of interval: tier, interval
			endif
			appendFileLine: output$, "t ", tier, " ", end, " ", replace$ (label$, newline$, "\n", 0)
		endfor
	endfor
	removeObject: sound, events, grid, matrix, synthesiser
endfor
