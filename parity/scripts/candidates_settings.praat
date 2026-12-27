# Included by measure_candidates.praat and measure_arbitrary_candidates.praat.
procedure everyAnalysis
    for method from 0 to 3
        if method = 0 or method = 2
            @analyse: method, 0, 50, 800, 15, 0, 0.03, 0.09, 0.5, 0.055, 0.35, 0.14
            @analyse: method, 0.021, 65, 500, 6, 1, 0.1, 0.05, 0.4, 0.02, 0.5, 0.2
        else
            @analyse: method, 0, 75, 600, 15, 0, 0, 0.03, 0.45, 0.01, 0.35, 0.14
            @analyse: method, 0.021, 65, 500, 6, 1, 0, 0.05, 0.4, 0.02, 0.5, 0.2
        endif
    endfor
endproc
