# Included by the scripts that measure pitch. Analyses the selected Sound; toPitch.pitch is 0 if Praat gives an error.
procedure toPitch: .method, .step, .floor, .ceiling, .candidates, .accurate, .attenuation, .silence, .voicing, .octave, .jump, .change
    .accurate$ = if .accurate then "yes" else "no" fi
    if .method = 0
        nocheck To Pitch (filtered autocorrelation): .step, .floor, .ceiling, .candidates, .accurate$, .attenuation, .silence, .voicing, .octave, .jump, .change
    elsif .method = 1
        nocheck To Pitch (raw autocorrelation): .step, .floor, .ceiling, .candidates, .accurate$, .silence, .voicing, .octave, .jump, .change
    elsif .method = 2
        nocheck To Pitch (filtered cross-correlation): .step, .floor, .ceiling, .candidates, .accurate$, .attenuation, .silence, .voicing, .octave, .jump, .change
    else
        nocheck To Pitch (raw cross-correlation): .step, .floor, .ceiling, .candidates, .accurate$, .silence, .voicing, .octave, .jump, .change
    endif
    .pitch = if numberOfSelected ("Pitch") = 1 then selected ("Pitch") else 0 fi
endproc
