# One of the cases in align_cases.tsv, for measure_align.praat. eSpeak speaks slightly differently after every text, so
# each part runs in a Praat of its own.
form: "Align"
	natural: "Case", "1"
	word: "Part", "align"
	sentence: "Output", ""
endform
cases = Read Strings from raw text file: "align_cases.tsv"
line$ = Get string: case + 1
field$# = splitBy$# (line$, tab$)
name$ = field$# [1]
language$ = field$# [5]
text$ = replace$ (field$# [6], "\n", newline$, 0)
if field$# [2] = "pauses"
	@pauses
	whole = selected ("Sound")
else
	whole = Read from file: "../../" + field$# [2]
endif
start = number (field$# [3])
end = number (field$# [4])
if end = 0
	end = Get total duration
endif
out$ = output$ + "/" + name$ + ".txt"

if part$ = "align"
	writeFileLine: out$, "case", tab$, field$# [2], tab$, start, tab$, end, tab$, language$, tab$, field$# [6]
	@align
else
	# As in SpeechSynthesizer_Sound_TextInterval_align.
	sound = Extract part: start, end, "rectangular", 1, "yes"
	@trim: sound, -30, 0.1
	trimmed = trim.sound
	duration = trim.end - trim.start
	selectObject: trimmed
	duration = Get total duration
	rate = Get sampling frequency
	appendFileLine: out$, "sounding", tab$, trim.start, tab$, trim.end
	words = size (splitByWhitespace$# (text$))
	perMinute = floor (0.5 * (60 * words / duration + 60 * (length (text$) / 5) / duration))
	appendFileLine: out$, "rate", tab$, perMinute
	Debug: "no", -2
	synthesiser = Create SpeechSynthesizer: language$, "Female1"
	Speech output settings: 22050, 0.01, 1, 1, 175, "IPA"
	# The settings above allow 80 to 450 words per minute, as eSpeak itself.
	Speech output settings: 22050, 0.01, 1, 1, min (450, max (80, perMinute)), "IPA"
	To Sound: text$, "yes"
	speech = selected ("Sound")
	events = selected ("Table")
	selectObject: speech
	Save as FLAC file: output$ + "/" + name$ + ".flac"
	selectObject: events
	rows = Get number of rows
	for row to rows
		type = Get value: row, "type"
		position = Get value: row, "t-pos"
		ms = Get value: row, "a-pos"
		id$ = ""
		if type = 7
			id$ = Get value: row, "id"
		endif
		appendFileLine: out$, "event", tab$, type, tab$, position, tab$, ms, tab$, id$
	endfor
	selectObject: speech
	if rate <> 22050
		speech = Resample: rate, 50
	endif
	@trim: speech, -40, 0.05
	synthesised = trim.sound
	selectObject: synthesised
	synthesisedDuration = Get total duration
	ratio = max (duration / synthesisedDuration, synthesisedDuration / duration)
	slope = if ratio < 1.5 then 4 else if ratio < 2 then 3 else if ratio < 3 then 2 else 1 fi fi fi
	slopes$# = { "no restriction", "1/3 < slope < 3", "1/2 < slope < 2", "2/3 < slope < 3/2" }
	selectObject: trimmed, synthesised
	dtw = To DTW: 0.02, 0.005, 0, slopes$# [slope]
	distance = Get distance (weighted)
	xEnd = Get end time (x)
	yEnd = Get end time (y)
	appendFileLine: out$, "warp", tab$, slope, tab$, trim.start, tab$, xEnd, tab$, yEnd, tab$, distance
	columns = Get number of frames (x)
	rows = Get number of frames (y)
	for i to 40
		x = trim.start + (xEnd - trim.start) * (i - 0.5) / 40
		y = Get y time from x time: x
		# Outside the frames, Praat would read any place in memory.
		column = Get frame number from time (x): x
		row = Get frame number from time (y): y
		z = 0
		if round (column) >= 1 and round (column) <= columns and round (row) >= 1 and round (row) <= rows
			z = Get distance value: x, y
		endif
		appendFileLine: out$, "at", tab$, x, tab$, y, tab$, z
	endfor
endif

procedure trim: .sound, .threshold, .shortest
	selectObject: .sound
	Trim silences: 0, "yes", 200, 0.005, .threshold, .shortest, .shortest, "yes", "trimmed"
	.grid = selected ("TextGrid")
	.sound = selected ("Sound")
	selectObject: .grid
	.start = Get start time
	.end = Get end time
	.last = Get number of intervals: 2
	.label$ = Get label of interval: 2, 1
	if .label$ = "trimmed"
		.start = Get end time of interval: 2, 1
	endif
	.label$ = Get label of interval: 2, .last
	if .label$ = "trimmed"
		.end = Get start time of interval: 2, .last
	endif
endproc

# Three sentences with digital silence between and after them.
procedure pauses
	.name$# = { "sentence_woman", "batch/slt_land", "batch/slt_old" }
	.pause# = { 0.7, 0.4, 0.5 }
	for .i to 3
		.sound [.i] = Read from file: "../../web/samples/" + .name$# [.i] + ".wav"
		.silence [.i] = Create Sound from formula: "pause", 1, 0, .pause# [.i], 16000, "0"
	endfor
	selectObject: .sound [1], .silence [1], .sound [2], .silence [2], .sound [3], .silence [3]
	Concatenate
endproc

procedure align
	selectObject: whole
	grid = To TextGrid: "text", ""
	interval = 1
	if start > 0
		Insert boundary: 1, start
		interval = 2
	endif
	.duration = Get total duration
	if end < .duration
		Insert boundary: 1, end
	endif
	Set interval text: 1, interval, text$
	selectObject: whole, grid
	nocheck Align interval: 1, interval, language$, "yes", "yes"
	selectObject: grid
	tiers = Get number of tiers
	if tiers = 1
		appendFileLine: out$, "refused"
	else
		for tier from 2 to 3
			n = Get number of intervals: tier
			for i to n
				t1 = Get start time of interval: tier, i
				t2 = Get end time of interval: tier, i
				label$ = Get label of interval: tier, i
				appendFileLine: out$, if tier = 2 then "word" else "phone" fi, tab$, t1, tab$, t2, tab$, replace$ (label$, newline$, "\n", 0)
			endfor
		endfor
	endif
	removeObject: grid
endproc
