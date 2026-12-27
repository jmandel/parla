# Sounds through the filters of linear predictions, for two settings of lpc_settings.praat, both with Burg's method.
# See write_sound.praat for the lines; the labels are the number of the setting and what was done.
form: "Measure LPC filters"
    sentence: "Audio", ""
    sentence: "Output", ""
endform
include lpc_settings.praat
include write_sound.praat
files$# = fileNames$# (audio$ + "/*.wav")
for file to size (files$#)
    original = Read from file: audio$ + "/" + files$# [file]
    duration = Get total duration
    txt$ = output$ + "/" + files$# [file] - ".wav" + ".txt"
    writeFile: txt$
    for setting to 2
        selectObject: original
        @prepare: setting
        sound = selected ("Sound")
        channels = Get number of channels
        @analyse: 3, setting
        lpc = selected ("LPC")
        plusObject: sound
        source = Filter (inverse)
        # Praat leaves a second channel as it is.
        Extract one channel: 1
        @writeSound: string$ (setting) + " inverse"
        selectObject: sound
        peak = Get absolute extremum: 0, 0, "none"
        # In silence there are no coefficients, and then Praat crashes.
        if peak > 0
            selectObject: lpc, sound
            Filter (inverse) with filter at time: "Both", 0.4 * duration
            @writeSound: string$ (setting) + " inverse at"
        endif
        for gain from 0 to 1
            selectObject: lpc, source
            Filter: gain
            Extract one channel: 1
            @writeSound: string$ (setting) + " filter " + string$ (gain)
        endfor
        # A source that ends earlier; and one with another rate, the recording itself.
        selectObject: source
        part = Extract part: 0, 0.7 * duration, "rectangular", 1, "yes"
        plusObject: lpc
        Filter: 1
        Extract one channel: 1
        @writeSound: string$ (setting) + " filter part"
        selectObject: original
        other = Extract part: 0, 0.7 * duration, "rectangular", 1, "yes"
        plusObject: lpc
        Filter: 1
        Extract one channel: 1
        @writeSound: string$ (setting) + " filter recording"
        # And one with a rate that has to be raised, in both settings.
        selectObject: source
        low = noprogress Resample: 16000, 50
        lowPart = Extract part: 0, 0.7 * duration, "rectangular", 1, "yes"
        plusObject: lpc
        Filter: 1
        Extract one channel: 1
        @writeSound: string$ (setting) + " filter resampled"
        for place from 0 to 1
            selectObject: lpc, source
            Filter with filter at time: "Both", (0.4 + 0.2 * place) * duration
            @writeSound: string$ (setting) + " filter at " + string$ (place)
        endfor
        removeObject: sound, lpc, source, part, other, low, lowPart
        select all
        minusObject: original
        if numberOfSelected () > 0
            Remove
        endif
    endfor
    removeObject: original
endfor
