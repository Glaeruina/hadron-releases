# EXP-078 : ce que la carte au large montre hors des bornes des cartes étroites (< 342 pixels).
# Pour chaque carte : les colonnes ajoutées de chaque côté (l'image centrée sur ses bornes), sur
# les lignes que la caméra peut montrer ; les couleurs du sol (low.png) et les pixels opaques de
# ce qui passe devant (high.png). python -I tools/carte-large/margins.py <dossier> (README.md)
import os
import struct
import sys
import zlib
from collections import Counter


class png:
    """Un lecteur PNG minimal (8 bits, RGB ou RGBA, sans entrelacement) : pas de dépendance."""

    @staticmethod
    def read(path):
        data = open(path, 'rb').read()
        pos, chunks = 8, b''
        while pos < len(data):
            n, kind = struct.unpack('>I4s', data[pos:pos + 8])
            body = data[pos + 8:pos + 8 + n]
            if kind == b'IHDR':
                w, h, depth, color = struct.unpack('>IIBB', body[:10])
            if kind == b'IDAT':
                chunks += body
            pos += 12 + n
        raw = zlib.decompress(chunks)
        bpp = 4 if color == 6 else 3
        stride = w * bpp
        rows, prev, i = [], bytearray(stride), 0
        for _ in range(h):
            f = raw[i]
            line = bytearray(raw[i + 1:i + 1 + stride])
            i += 1 + stride
            for x in range(stride):
                a = line[x - bpp] if x >= bpp else 0
                b = prev[x]
                c = prev[x - bpp] if x >= bpp else 0
                if f == 1:
                    line[x] = (line[x] + a) & 255
                elif f == 2:
                    line[x] = (line[x] + b) & 255
                elif f == 3:
                    line[x] = (line[x] + (a + b) // 2) & 255
                elif f == 4:
                    p = a + b - c
                    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                    line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
            rows.append([tuple(line[x * bpp:x * bpp + bpp]) for x in range(w)])
            prev = line
        return w, h, rows


base = sys.argv[1]

WIDE = 342
rows_out = []
for line in open(os.path.join(base, 'bounds.txt'), encoding='utf-8'):
    _, name, x0, y0, x1, y1 = line.split()
    x0, y0, x1, y1 = map(int, (x0, y0, x1, y1))
    width = x1 - x0
    if width >= WIDE:
        continue
    left = x0 - (WIDE - width) // 2
    cols = [x % 512 for x in range(left, x0)] + [x % 512 for x in range(x1, left + WIDE)]
    rows = [y % 512 for y in range(y0, max(y1, y0 + 192))]
    _, _, low = png.read(os.path.join(base, name, 'low.png'))
    _, _, high = png.read(os.path.join(base, name, 'high.png'))
    colors = Counter(low[y][x][:3] for y in rows for x in cols)
    top, share = colors.most_common(1)[0]
    total = sum(colors.values())
    opaque = sum(1 for y in rows for x in cols if len(high[y][x]) == 4 and high[y][x][3] > 0)
    rows_out.append((share / total, name, width, len(colors), '#%02x%02x%02x' % top, opaque))
rows_out.sort()
for frac, name, width, n, top, opaque in rows_out:
    print(f'{name:24s} largeur {width:3d}  couleurs {n:4d}  dominante {top} {100 * frac:5.1f} %  devant opaques {opaque}')
