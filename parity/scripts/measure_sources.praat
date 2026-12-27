# Sounds made from pulses and from pitch curves, before any formants of a vowel.
form: "Measure sources"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
include write_sound.praat

files$# = fileNames$#: audio$ + "/*.wav"
for ifile to size (files$#)
    name$ = files$# [ifile] - ".wav"
    sound = Read from file: audio$ + "/" + files$# [ifile]
    txt$ = out$ + "/" + name$ + ".txt"
    writeFile: txt$, ""
    d = Get total duration
    pulses = noprogress To PointProcess (periodic, cc): 75, 600
    Save as short text file: out$ + "/" + name$ + ".PointProcess"
    @phonation: 44100, 1, 0.05, 0.7, 0.03, 3, 4
    @phonation: 22050, 0.7, 0.012, 0.5, 0.1, 2, 3
    @phonation: 16000, 1.2, 0.02, 0.9, 0, 2.5, 4.5
    @phonation: 44100, 0.8, 0.004, 0.3, 0.2, 5, 2
    @pulseTrain: 44100, 1, 0.05, 2000
    @pulseTrain: 44100, 0.7, 0.05, 30
    @pulseTrain: 11025, 0.5, 0.008, 3
    selectObject: pulses
    To Sound (hum)
    @writeSound: "hum"

    contour = Create PitchTier: "contour", 0, d
    Add point: 0.1 * d, 120
    Add point: 0.45 * d, 310
    Add point: 0.5 * d, 90
    Add point: 0.9 * d, 200
    To Sound (phonation): 44100, 0.9, 0.05, 0.6, 0.05, 3, 4, "yes"
    @writeSound: "contour phonation hum"
    selectObject: contour
    To Sound (pulse train): 22050, 0.7, 0.05, 30, "yes"
    @writeSound: "contour pulses hum"
    selectObject: contour
    To Sound (sine): 44100
    @writeSound: "contour sine 44100"
    selectObject: contour
    To Sound (sine): 8000
    @writeSound: "contour sine 8000"
    removeObject: sound, pulses, contour
endfor

procedure phonation: .rate, .adapt, .maximum, .open, .collision, .power1, .power2
    selectObject: pulses
    To Sound (phonation): .rate, .adapt, .maximum, .open, .collision, .power1, .power2
    @writeSound: "phonation " + string$ (.rate) + " " + string$ (.adapt) + " " + string$ (.maximum) + " " + string$ (.open) + " " + string$ (.collision) + " " + string$ (.power1) + " " + string$ (.power2)
endproc

procedure pulseTrain: .rate, .adapt, .time, .depth
    selectObject: pulses
    To Sound (pulse train): .rate, .adapt, .time, .depth
    @writeSound: "pulses " + string$ (.rate) + " " + string$ (.adapt) + " " + string$ (.time) + " " + string$ (.depth)
endproc
