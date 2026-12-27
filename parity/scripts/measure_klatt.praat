# "Create KlattGrid from vowel" and its sound, and the sound of a KlattGrid with moving pitch and formants,
# such as the vowel editor extracts.
form: "Measure klatt"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include write_sound.praat
txt$ = out$ + "/vowels.txt"
writeFile: txt$, ""

@vowel: 0.4, 125, 800, 50, 1200, 50, 2300, 100, 2800, 0.05, 1000
@vowel: 0.25, 220, 300, 60, 2300, 90, 3000, 150, 3700, 0.08, 900
@vowel: 1.1, 81.3, 320, 40, 800, 70, 0, 100, 0, 0.1, 0
@vowel: 0.05, 60, 500, 80, 1500, 80, 2500, 80, 3500, 0.03, 2500
@vowel: 0.3, 400.7, 0, 50, 1000, 50, 0, 50, 3000, 0.05, 1200

for case to 2
    klatt = Create KlattGrid: "moving", 0, 0.6, 4, 0, 0, 0, 0, 0, 0
    Add pitch point: 0, 150
    Add pitch point: 0.4, 95
    Add pitch point: 0.6, 210
    Add voicing amplitude point: 0, 90
    @formant: 1, 700, 70, 350, 35
    @formant: 2, 1200, 120, 2200, 220
    @formant: 3, 2500, 250, 2500, 250
    # Above half the lower sampling frequency for a while.
    @formant: 4, 3500, 350, 4600, 460
    if case = 1
        To Sound
        @writeSound: "moving 44100"
    else
        To Sound (special): 0, 0, 8000, "yes", "yes", "yes", "yes", "yes", "yes", "Powers in tiers", "yes", "yes", "yes", "Cascade", 1, 4, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, "yes"
        @writeSound: "moving 8000"
    endif
    removeObject: klatt
endfor

# The same voice with other formants.
@pair: "before", 700, 1200, 2500, 60
@pair: "after", 450, 1900, 2600, 90

procedure pair: .label$, .f1, .f2, .f3, .b
    klatt = Create KlattGrid: "pair", 0, 0.5, 4, 0, 0, 0, 0, 0, 0
    Add pitch point: 0, 150
    Add pitch point: 0.5, 95
    Add voicing amplitude point: 0, 90
    @formant: 1, .f1, .b, .f1, .b
    @formant: 2, .f2, 2 * .b, .f2, 2 * .b
    @formant: 3, .f3, 3 * .b, .f3, 3 * .b
    @formant: 4, 3500, 350, 3500, 350
    To Sound
    @writeSound: "pair " + .label$
    removeObject: klatt
endproc

procedure formant: .i, .f, .b, .f2, .b2
    Add oral formant frequency point: .i, 0.1, .f
    Add oral formant bandwidth point: .i, 0.1, .b
    Add oral formant frequency point: .i, 0.5, .f2
    Add oral formant bandwidth point: .i, 0.5, .b2
endproc

procedure vowel: .d, .pitch, .f1, .b1, .f2, .b2, .f3, .b3, .f4, .fraction, .interval
    .klatt = Create KlattGrid from vowel: "a", .d, .pitch, .f1, .b1, .f2, .b2, .f3, .b3, .f4, .fraction, .interval
    To Sound
    appendFileLine: txt$, "vowel", tab$, .d, tab$, .pitch, tab$, .f1, tab$, .b1, tab$, .f2, tab$, .b2, tab$, .f3, tab$, .b3, tab$, .f4, tab$, .fraction, tab$, .interval
    @writeSound: "vowel"
    removeObject: .klatt
endproc
