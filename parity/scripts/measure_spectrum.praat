# Spectrum of every recording, exact length and zero-padded to a power of two.
# Lines: a keyword, then tab-separated numbers. Long spectra list every `step`th bin;
# the energies of 100 adjacent bands cover the rest.
form: "Measure spectra"
    sentence: "Audio", "../audio"
    sentence: "Output", "../expected/spectrum"
endform
files$# = fileNames$# (audio$ + "/*.wav")
for ifile to size (files$#)
    sound = Read from file: audio$ + "/" + files$# [ifile]
    out$ = output$ + "/" + files$# [ifile] - ".wav" + ".txt"
    writeFile: out$, ""
    for fast from 0 to 1
        selectObject: sound
        spectrum = To Spectrum: if fast then "yes" else "no" fi
        nx = Get number of bins
        dx = Get bin width
        xmax = Get highest frequency
        appendFileLine: out$, "spectrum", tab$, fast, tab$, nx, tab$, dx, tab$, xmax
        for power to 2
            cog = Get centre of gravity: power
            sd = Get standard deviation: power
            skewness = Get skewness: power
            kurtosis = Get kurtosis: power
            appendFileLine: out$, "moments", tab$, power, tab$, cog, tab$, sd, tab$, skewness, tab$, kurtosis
        endfor
        energy = Get band energy: 0, 0
        appendFileLine: out$, "band", tab$, 0, tab$, 0, tab$, energy
        for band to 100
            low = (band - 1) / 100 * xmax
            high = band / 100 * xmax
            energy = Get band energy: low, high
            appendFileLine: out$, "band", tab$, low, tab$, high, tab$, energy
        endfor
        table = Tabulate: "no", "no", "no", "no", "no", "yes"
        selectObject: spectrum
        step = if nx < 2500 then 1 else ceiling (nx / 500) fi
        for i from 0 to (nx - 1) div step + 1
            bin = min (nx, 1 + i * step)
            re = Get real value in bin: bin
            im = Get imaginary value in bin: bin
            db = object [table, bin, "pow(dB/Hz)"]
            appendFileLine: out$, "bin", tab$, bin, tab$, re, tab$, im, tab$, db
        endfor
        back = To Sound
        n = Get number of samples
        rate = Get sampling frequency
        end = Get end time
        appendFileLine: out$, "sound", tab$, n, tab$, rate, tab$, end
        for i to 200
            sample = ceiling (i / 200 * n)
            value = Get value at sample number: 1, sample
            appendFileLine: out$, "sample", tab$, sample, tab$, value
        endfor
        appendFileLine: out$, "end", tab$, fast
        removeObject: spectrum, table, back
    endfor
    removeObject: sound
endfor
