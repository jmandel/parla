# The samples that Praat reads from the files in parity/formats, and what it writes for them.
form: "Measure"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/formats"
endform
folder$ = audio$ + "/../formats/"
files$# = { "u8.wav", "s16le.wav", "s24le.wav", "s32le.wav", "f32le.wav", "f64.wav", "mulaw.wav", "alaw.wav",
... "extensible.wav", "s8.aiff", "s16be.aiff", "s24be.aiff", "s32be.aiff", "sowt.aifc", "s16.flac", "s24.flac",
... "speech.mp3", "speech_no_info.mp3", "speech_id3v1.mp3", "stereo_id3v2.mp3" }
for i to size (files$#)
    s = Read from file: folder$ + files$# [i]
    @writeSamples: files$# [i]
    removeObject: s
endfor

@saveAsWav: "clipping.wav"
@saveAsWav: "extensible.wav"

procedure saveAsWav: .name$
    .s = Read from file: folder$ + .name$
    Save as WAV file: output$ + "/" + .name$
    removeObject: .s
endproc

procedure writeSamples: .name$
    .out$ = output$ + "/" + .name$ + ".txt"
    .nx = Get number of samples
    .ny = Get number of channels
    .rate = Get sampling frequency
    .end = Get end time
    writeFileLine: .out$, .nx, " ", .ny, " ", .rate, " ", .end
    # The lossy files only need enough to fix the timing.
    for .i to min (.nx, 3000)
        .line$ = ""
        for .c to .ny
            .value = object [s, .c, .i]
            .line$ = .line$ + string$ (.value) + " "
        endfor
        appendFileLine: .out$, .line$
    endfor
endproc
