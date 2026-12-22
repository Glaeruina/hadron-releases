import sys, os, struct, collections
sys.path.insert(0, os.path.dirname(__file__))
from cmp_mlz import lz10, parse
def codes(p):
    b = open(p, "rb").read()
    if b[0] == 0x10: b = lz10(b)
    out = set(); at = b.find(b"PAMC")
    while at >= 0:
        first, last, method = struct.unpack_from("<HHH", b, at + 8)
        d = at + 20
        if method == 2:
            n = struct.unpack_from("<H", b, d)[0]
            out |= {struct.unpack_from("<H", b, d + 2 + 4*i)[0] for i in range(n)}
        else:
            out |= set(range(first, last + 1))
        at = b.find(b"PAMC", at + 4)
    return out
usa, eu = sys.argv[1], sys.argv[2]
U = codes(f"{usa}/data/msg/nitro_font_latin_L.lz"); E = codes(f"{eu}/data/msg/nitro_font_latin_L.lz")
print("USA", len(U), "EU", len(E), "EU en plus:", "".join(bytes([c]).decode("cp1252","replace") for c in sorted(E - U) if c < 256), "USA en plus:", sorted(U - E))
# octets employés par les textes localisés et absents de chaque police
for suf in ["_en", "_fr", "_de", "_es", "_it"]:
    used = collections.Counter()
    for d, _, fs in os.walk(f"{eu}/data"):
        for f in fs:
            if f.endswith((".cbmg" + suf, ".mlz" + suf)):
                b = open(os.path.join(d, f), "rb").read()
                if b[0] == 0x10: b = lz10(b)
                try: ms = parse(b)[1]
                except Exception: print('  illisible', f); continue
                for m in ms:
                    i = 0
                    while i < len(m):
                        if m[i] == 0x1A: i += m[i+1]; continue
                        used[m[i]] += 1; i += 1
    miss = {bytes([c]).decode("cp1252","replace"): n for c, n in used.items() if c not in U and c >= 0x20}
    missE = {bytes([c]).decode("cp1252","replace"): n for c, n in used.items() if c not in E and c >= 0x20}
    print(suf, "absents de la police USA:", miss, "| de la police EU:", missE)
