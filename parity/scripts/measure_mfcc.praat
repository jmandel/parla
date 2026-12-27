# What the alignment of a text needs of a sound: where it starts and ends without silence, and MFCC.
# Lines: a keyword, then tab-separated numbers.
form: "Measure"
	sentence: "Audio", ""
	sentence: "Output", ""
endform
files$# = fileNames$# (audio$ + "/*.wav")
thresholds# = { -30, -40, -20 }
silences# = { 0.1, 0.05, 0.03 }
widths# = { 0.02, 0.015, 0.008 }
steps# = { 0.005, 0.01, 0.0033 }
for file to size (files$#)
	stereo = Read from file: audio$ + "/" + files$# [file]
	sound = Convert to mono
	out$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
	writeFile: out$
	for setting to 3
		selectObject: sound
		appendFile: out$, "trim", tab$, thresholds# [setting], tab$, silences# [setting]
		grid = 0
		nocheck Trim silences: 0, "yes", 200, 0.005, thresholds# [setting], silences# [setting], silences# [setting], "yes", "trimmed"
		if numberOfSelected ("TextGrid") = 1
			grid = selected ("TextGrid")
			trimmed = selected ("Sound")
			selectObject: grid
			start = Get start time
			end = Get end time
			last = Get number of intervals: 2
			label$ = Get label of interval: 2, 1
			if label$ = "trimmed"
				start = Get end time of interval: 2, 1
			endif
			label$ = Get label of interval: 2, last
			if label$ = "trimmed"
				end = Get start time of interval: 2, last
			endif
			selectObject: trimmed
			n = Get number of samples
			t1 = Get time from sample number: 1
			last = Get value at sample number: 1, n
			appendFileLine: out$, tab$, start, tab$, end, tab$, n, tab$, t1, tab$, last
			removeObject: grid, trimmed
		else
			appendFileLine: out$
		endif
	endfor
	for setting to 3
		selectObject: sound
		duration = Get total duration
		if duration > 2 * widths# [setting]
			mfcc = To MFCC: 12, widths# [setting], steps# [setting], 100, 100, 0
			n = Get number of frames
			t1 = Get time from frame number: 1
			appendFileLine: out$, "mfcc", tab$, widths# [setting], tab$, steps# [setting], tab$, n, tab$, t1
			table = To TableOfReal: "no"
			frame = 1
			while frame <= n
				appendFile: out$, "frame", tab$, frame - 1
				for i to 12
					value = Get value: frame, i
					appendFile: out$, tab$, value
				endfor
				appendFileLine: out$
				frame += if setting = 1 then 5 else 25 fi
			endwhile
			removeObject: mfcc, table
		endif
	endfor
	removeObject: stereo, sound
endfor
