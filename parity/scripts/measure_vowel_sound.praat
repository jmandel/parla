# The sound of Praat's VowelEditor. The editor itself cannot be scripted, so this takes the same steps as
# VowelEditor_createTargetSound with commands: a FormantGrid and a PitchTier, pulses, filter, peak, fades.
form: "Measure vowel sound"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include write_sound.praat
txt$ = out$ + "/vowels.txt"
writeFile: txt$, ""

@standard
# Clicks: one place, held for 0.05 s at least.
@click: "a click", 0.05, 730, 1100
@click: "i click", 0.3, 300, 2300
@click: "u click", 1.2, 320, 800
# The form of "New trajectory".
@begin: "new trajectory"
@place: 0, 700, 1200
@place: 0.2, 350, 800
@finish
# A drawn path.
@begin: "drawn"
@place: 0, 300, 2300
@place: 0.03, 320, 2250
@place: 0.11, 450, 1900
@place: 0.15, 450, 1900
@place: 0.42, 850, 1400
@finish
# Pitch falls and rises, also outside its limits.
f0 = 220
slope = -1.5
@begin: "falling"
@place: 0, 400, 2000
@place: 0.3, 600, 1700
@place: 0.8, 350, 800
@finish
f0 = 900
slope = 2
@begin: "rising past the maximum"
@place: 0, 400, 2000
@place: 0.4, 600, 1700
@place: 0.9, 350, 800
@finish
f0 = 100
slope = 0.3
rate = 16000
q1 = 6
q2 = 14
higher# = { 2700, 120, 3300, 200, 4500, 450 }
@begin: "other settings"
@place: 0, 500, 1500
@place: 0.25, 250, 2400
@place: 0.5, 500, 1500
@finish
rate = 8000
higher# = { }
@click: "two formants", 0.1, 500, 1500

procedure standard
    rate = 44100
    f0 = 140
    slope = 0
    q1 = 10
    q2 = 10
    higher# = { 2500, 250, 3500, 350 }
endproc

procedure click: .label$, .duration, .f1, .f2
    @begin: .label$
    @place: 0, .f1, .f2
    @place: .duration, .f1, 1.00001 * .f2
    @finish
endproc

procedure begin: .label$
    n = 0
endproc

procedure place: .time, .f1, .f2
    n += 1
    time [n] = .time
    f1 [n] = .f1
    f2 [n] = .f2
endproc

procedure finish
    .end = time [n]
    .formants = 2 + size (higher#) / 2
    .grid = Create FormantGrid: "vowel", 0, .end, .formants, 500, 1000, 50, 50
    for .i to .formants
        Remove formant points between: .i, 0, .end
        Remove bandwidth points between: .i, 0, .end
    endfor
    .pitch = Create PitchTier: "vowel", 0, .end
    for .i to n
        selectObject: .grid
        Add formant point: 1, time [.i], f1 [.i]
        Add bandwidth point: 1, time [.i], f1 [.i] / q1
        Add formant point: 2, time [.i], f2 [.i]
        Add bandwidth point: 2, time [.i], f2 [.i] / q2
        for .h from 3 to .formants
            Add formant point: .h, time [.i], higher# [2 * .h - 5]
            Add bandwidth point: .h, time [.i], higher# [2 * .h - 4]
        endfor
        selectObject: .pitch
        Add point: time [.i], min (2000, max (20, f0 * 2 ^ (slope * time [.i])))
    endfor
    .source = To Sound (pulse train): rate, 0.7, 0.05, 30, "no"
    plusObject: .grid
    .sound = Filter (no scale)
    Scale peak: 0.99
    .n = Get number of samples
    .fade = floor (0.005 / (1 / rate))
    # From the first sample that is not 0 in 16 bits.
    .first = 0
    .i = 1
    while .first = 0
        .value = Get value at sample number: 1, .i
        if abs (.value) >= 0.5 / 2 ^ 16
            .first = .i
        endif
        .i += 1
    endwhile
    .last = .first + .fade - 1
    Formula: "if col < .first then 0 else if col <= .last then self * 0.5 * (1 - cos (pi * (col - .first) / (.fade - 1))) else self fi fi"
    .from = .n - .fade + 1
    Formula: "if col >= .from then self * 0.5 * (1 + cos (pi * (col - .from) / (.fade - 1))) else self fi"
    # What an extracted grid would hold, and the pitch.
    appendFileLine: txt$, "settings", tab$, rate, tab$, f0, tab$, slope, tab$, q1, tab$, q2
    for .h from 3 to .formants
        appendFileLine: txt$, "higher", tab$, higher# [2 * .h - 5], tab$, higher# [2 * .h - 4]
    endfor
    for .i to n
        appendFileLine: txt$, "place", tab$, time [.i], tab$, f1 [.i], tab$, f2 [.i]
    endfor
    @writeSound: begin.label$
    removeObject: .grid, .pitch, .source
endproc
