# Creates the synthetic recordings in parity/audio. Run: praat --FULL-TRUST --run make_audio.praat <output folder>
form: "Make audio"
    sentence: "Folder", "../audio"
endform
random_initializeWithSeedUnsafelyButPredictably (20261226)

# Connected speech.
procedure say: .name$, .language$, .voice$, .rate, .text$
    .synth = Create SpeechSynthesizer: .language$, .voice$
    .sound = To Sound: .text$, "no"
    .out = Resample: .rate, 50
    Scale peak: 0.8
    Save as WAV file: folder$ + "/" + .name$ + ".wav"
    removeObject: .synth, .sound, .out
endproc
@say: "sentence_male", "English (America)", "Male1", 44100, "The north wind and the sun were arguing about which of them was stronger."
@say: "sentence_female", "English (America)", "Female1", 16000, "She had your dark suit in greasy wash water all year."

# A gliding voice with irregular periods and breath noise: jitter, shimmer, HNR and voice breaks are all non-trivial.
procedure voice: .name$, .rate, .f0a, .f0b, .jitter, .noise, .f1, .f2, .f3
    .pt = Create PitchTier: "p", 0, 1.6
    for .i from 0 to 160
        .t = .i / 100
        Add point: .t, (.f0a + (.f0b - .f0a) * .t / 1.6) * (1 + randomGauss (0, .jitter))
    endfor
    .pp = To PointProcess
    Remove points between: 0.9, 1.0
    .src = To Sound (phonation): .rate, 1, 0.05, 0.7, 0.03, 3, 4
    Formula: ~ self + randomGauss (0, .noise) * (x > 0.1 and x < 1.5)
    .fg = Create FormantGrid: "f", 0, 1.6, 5, 550, 1100, 60, 50
    for .k to 3
        .v = .f'.k'
        Remove formant points between: .k, 0, 1.6
        Add formant point: .k, 0.2, .v
        Add formant point: .k, 1.4, .v * 1.15
    endfor
    selectObject: .src, .fg
    .out = Filter
    Formula: ~ self * (0.6 + 0.4 * sin (2 * pi * 1.3 * x))
    Scale peak: 0.7
    Save as WAV file: folder$ + "/" + .name$ + ".wav"
    removeObject: .pt, .pp, .src, .fg, .out
endproc
@voice: "voice_low", 44100, 95, 140, 0.006, 0.002, 500, 1300, 2500
@voice: "voice_high", 22050, 320, 210, 0.015, 0.01, 750, 1800, 2900
@voice: "voice_creaky", 48000, 60, 85, 0.05, 0.004, 650, 1100, 2400

# Edge cases.
s = Create Sound from formula: "stereo", 2, 0, 0.8, 32000, "if row = 1 then 0.3 * sin (2 * pi * 180 * x) + 0.1 * sin (2 * pi * 360 * x) else 0.2 * sin (2 * pi * 181 * x + 1) + 0.05 fi"
Save as WAV file: folder$ + "/stereo_offset.wav"
s = Create Sound from formula: "silence", 1, 0, 0.5, 16000, "0"
Save as WAV file: folder$ + "/silence.wav"
s = Create Sound from formula: "noise", 1, 0, 0.7, 16000, "if x > 0.2 and x < 0.5 then randomGauss (0, 0.1) else 0 fi"
Save as WAV file: folder$ + "/noise_burst.wav"
s = Create Sound from formula: "short", 1, 0, 0.07, 44100, "0.5 * sin (2 * pi * 200 * x)"
Save as WAV file: folder$ + "/short.wav"
