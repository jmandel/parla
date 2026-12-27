"""Takes eSpeak's data files out of Praat's source, which has them as C++ arrays.

Usage: python3 extract.py <praat>/external/espeak <output folder>

To add a language, copy its "<code>_dict" from the output to data/. Nothing else has to change.
"""
import os
import re
import sys

source, output = sys.argv[1:3]
ESCAPES = {"a": 7, "b": 8, "t": 9, "n": 10, "v": 11, "f": 12, "r": 13}
PIECE = re.compile(rb"\\([0-7]{1,3})|\\(.)|([^\\]+)", re.S)
STRING = rb'"((?:[^"\\\n]|\\.)*)"'
ARRAY = re.compile(rb"static unsigned char (\w+)\[\d+\]\s*=\s*\n((?:\s*" + STRING.replace(b"(", b"(?:", 1) + rb"\n)+)")
FILE = re.compile(rb'FileInMemory_createWithData \((\d+), (\w+), true, U"\./data/([^"]*)"\)')


def decode(literal):
    content = bytearray()
    for octal, letter, plain in PIECE.findall(literal):
        if octal:
            content.append(int(octal, 8))
        elif letter:
            content.append(ESCAPES.get(letter.decode(), letter[0]))
        else:
            content += plain
    return bytes(content)


for name in sorted(os.listdir(source)):
    if not re.fullmatch(r"espeak_praat_FileInMemorySet_add\w+\.cpp", name):
        continue
    with open(os.path.join(source, name), "rb") as f:
        code = f.read()
    arrays = {array: b"".join(map(decode, re.findall(STRING, strings))) for array, strings in ARRAY.findall(code)}
    files = FILE.findall(code)
    for length, array, path in files:
        assert len(arrays[array]) == int(length), path
        path = os.path.join(output, path.decode())
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(arrays[array])
    print(name, len(files), "files")
