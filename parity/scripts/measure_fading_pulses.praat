# Pulses of a voice that fades away: they end where it gets softer than 0.01 of the loudest peak, although the pitch
# analysis, which is told to ignore loudness, calls all of it voiced. No recording in the audio folder does this.
form: "Measure fading pulses"
    sentence: "Audio", ""
    sentence: "Out", ""
endform
@measure: "fading", "exp (-8 * x)"
# Praat goes from the middle of a voiced stretch to both sides.
@measure: "rising", "exp (-8 * (1 - x))"

procedure measure: .name$, .loudness$
    .sound = Create Sound from formula: .name$, 1, 0, 1, 16000, .loudness$ + " * (sin (2 * pi * 120 * x) + 0.5 * sin (4 * pi * 120 * x + 1) + 0.3 * sin (6 * pi * 120 * x + 2))"
    .pitch = noprogress To Pitch (raw autocorrelation): 0, 75, 600, 15, "no", 0, 0.45, 0.01, 0.35, 0.14
    Save as short text file: out$ + "/" + .name$ + ".Pitch"
    plusObject: .sound
    .pulses = noprogress To PointProcess (cc)
    Save as short text file: out$ + "/" + .name$ + ".PointProcess"
    removeObject: .sound, .pitch, .pulses
endproc
