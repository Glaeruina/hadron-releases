import sys, os, struct
sys.path.insert(0, os.path.dirname(__file__))
from cmp_mlz import lz10
def font(p):
    b = open(p, "rb").read(); b = lz10(b) if b[0] == 0x10 else b
    g = b.find(b"PLGC"); w, h, tb = b[g+8], b[g+9], struct.unpack_from("<H", b, g+10)[0]
    size = struct.unpack_from("<I", b, g+4)[0]
    tiles = [b[g+16+i*tb:g+16+(i+1)*tb] for i in range((size-16)//tb)]
    m = {}; at = b.find(b"PAMC")
    while at >= 0:
        first, last, method = struct.unpack_from("<HHH", b, at+8); d = at+20
        if method == 0:
            base = struct.unpack_from("<H", b, d)[0]
            for c in range(first, last+1): m[c] = base + c - first
        elif method == 1:
            for c in range(first, last+1):
                v = struct.unpack_from("<H", b, d + 2*(c-first))[0]
                if v != 0xFFFF: m[c] = v
        else:
            n = struct.unpack_from("<H", b, d)[0]
            for i in range(n):
                c, v = struct.unpack_from("<HH", b, d+2+4*i); m[c] = v
        at = b.find(b"PAMC", at+4)
    return tiles, m
for name in ["nitro_font_latin_L.lz", "nitro_font_L.lz"]:
    tu, mu = font(f"{sys.argv[1]}/data/msg/{name}"); te, me = font(f"{sys.argv[2]}/data/msg/{name}")
    diff = [c for c in sorted(set(mu) & set(me)) if tu[mu[c]] != te[me[c]]]
    print(name, "glyphes USA", len(mu), "EU", len(me), "différents :", [(hex(c), bytes([c]).decode("cp1252","replace") if c < 256 else "") for c in diff][:40])
def art(p, c):
    b = open(p, "rb").read(); b = lz10(b) if b[0] == 0x10 else b
    g = b.find(b"PLGC"); w, h, tb, _, depth = b[g+8], b[g+9], struct.unpack_from("<H", b, g+10)[0], b[g+12], b[g+14]
    tiles, m = font(p); t = tiles[m[c]]
    bits = "".join(f"{x:08b}" for x in t)
    rows = [bits[(y*w)*depth:(y+1)*w*depth] for y in range(h)]
    return (w, h, tb, depth), ["".join(" .:#"[int(r[i:i+depth], 2) if depth==2 else int(r[i:i+depth],2)>0 and 3 or 0] for i in range(0, len(r), depth)) for r in rows]
for c in (0x24, 0xA2, 0x41):
    for side in sys.argv[1:3]:
        info, rows = art(f"{side}/data/msg/nitro_font_latin_L.lz", c)
        print(side, hex(c), info); print("\n".join(rows))
