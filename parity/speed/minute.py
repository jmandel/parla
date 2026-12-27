"""Repeats a WAV file until it lasts a minute: minute.py IN.wav OUT.wav"""
import sys
import wave

with wave.open(sys.argv[1]) as source:
    parameters, data = source.getparams(), source.readframes(source.getnframes())
size = 60 * parameters.framerate * parameters.sampwidth * parameters.nchannels
with wave.open(sys.argv[2], "wb") as target:
    target.setparams(parameters)
    target.writeframes((data * (size // len(data) + 1))[:size])
