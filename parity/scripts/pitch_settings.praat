# Included by measure_pitch.praat and measure_arbitrary_pitch.praat.
procedure everyAnalysis
    for method from 0 to 3
        if method = 0 or method = 2
            @analyse: method, 0, 50, 800, 15, 0, 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
            @analyse: method, 0.01, 60, 400, 6, 1, 0.1, 0.05, 0.4, 0.02, 0.5, 0.2
            @analyse: method, 0.0073, 120, 1500, 3, 0, 0.01, 0.2, 0.6, 0.1, 0.1, 0.05
        else
            @analyse: method, 0, 75, 600, 15, 0, 0, 0.03, 0.45, 0.01, 0.35, 0.14
            @analyse: method, 0.01, 60, 400, 6, 1, 0, 0.05, 0.4, 0.02, 0.5, 0.2
            # A ceiling above some of the Nyquist frequencies, so that there are many candidates and it is clipped.
            @analyse: method, 0.0073, 120, 9000, 3, 0, 0, 0.0, 0.3, 0.005, 0.1, 0.05
        endif
    endfor
endproc
