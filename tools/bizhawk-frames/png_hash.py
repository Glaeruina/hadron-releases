"""L'empreinte de HadronFrames (FNV-1a 64 sur R, G, B de chaque pixel, ligne par ligne) calculée
sur des captures PNG de BizHawk, sans bibliothèque d'images : pour vérifier l'outil.

Usage : python -I tools/bizhawk-frames/png_hash.py <capture.png>…
Sortie : une ligne par fichier : nom;largeur;hauteur;empreinte.
"""
import struct
import sys
import zlib


def pixels(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    at, idat, width = 8, b"", 0
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and color in (2, 6) and body[12] == 0, "PNG non géré"
            channels = 3 if color == 2 else 4
        elif kind == b"IDAT":
            idat += body
        at += 12 + length
    raw, stride = zlib.decompress(idat), width * channels
    rows, prev = [], bytearray(stride)
    for y in range(height):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b, c = prev[i], (prev[i - channels] if i >= channels else 0)
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        prev = line
    return width, height, channels, rows


for path in sys.argv[1:]:
    width, height, channels, rows = pixels(path)
    h = 0xCBF29CE484222325
    for line in rows:
        for x in range(width):
            for k in range(3):
                h = ((h ^ line[x * channels + k]) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    print(f"{path};{width};{height};{h:016X}")
