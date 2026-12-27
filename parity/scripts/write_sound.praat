# Included by scripts that make sounds. Appends to txt$, of the selected sound: size, end and peak, and
# for each channel sums over soundBlocks blocks and about soundSamples samples. The sound is removed.

soundBlocks = 20
soundSamples = 60
procedure writeSound: .label$
    .sound = selected ("Sound")
    .n = Get number of samples
    .channels = Get number of channels
    .xmax = Get end time
    .x1 = Get time from sample number: 1
    .matrix = Down to Matrix
    .low = Get minimum
    .high = Get maximum
    appendFileLine: txt$, "result ", .label$, tab$, .channels, tab$, .n, tab$, .xmax, tab$, .x1, tab$, max (.high, -.low)
    for .channel to .channels
        selectObject: .matrix
        .x# = Get all values in row: .channel
        .block = ceiling (.n / soundBlocks)
        .from = 1
        while .from <= .n
            .to = min (.n, .from + .block - 1)
            .part# = part# (.x#, .from, .to)
            appendFileLine: txt$, "block", tab$, .channel - 1, tab$, .from - 1, tab$, .to, tab$, sum (.part#), tab$, sumOver (i to size (.part#), .part# [i] ^ 2)
            .from = .to + 1
        endwhile
        .step = max (1, floor (.n / soundSamples))
        .i = 1 + floor (.step / 3)
        while .i <= .n
            appendFileLine: txt$, "sample", tab$, .channel - 1, tab$, .i - 1, tab$, .x# [.i]
            .i = .i + .step
        endwhile
    endfor
    removeObject: .sound, .matrix
endproc
