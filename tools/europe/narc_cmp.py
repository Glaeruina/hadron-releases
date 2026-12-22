import sys, os, struct, collections
sys.path.insert(0, os.path.dirname(__file__))
from cmp_mlz import lz10
def narc(p):
    b = open(p, "rb").read()
    if b[0] == 0x10: b = lz10(b)
    if b[:4] != b"NARC": return None
    at = struct.unpack_from("<H", b, 0xC)[0]
    fat = at; n = struct.unpack_from("<H", b, fat + 8)[0]
    ranges = [struct.unpack_from("<II", b, fat + 12 + 8*i) for i in range(n)]
    fnt = fat + struct.unpack_from("<I", b, fat + 4)[0]
    img = fnt + struct.unpack_from("<I", b, fnt + 4)[0] + 8
    # noms : premier répertoire seulement (paquets plats)
    first = struct.unpack_from("<I", b, fnt + 8)[0]; q = fnt + 8 + first; names = []
    while len(names) < n and b[q]:
        ln = b[q] & 0x7F; names.append(b[q+1:q+1+ln].decode("ascii", "replace")); q += 1 + ln + (2 if b[q] & 0x80 else 0)
    out = {}
    for nm, (s, e) in zip(names, ranges):
        d = b[img+s:img+e]
        key = d[:4]
        cells = struct.unpack_from("<H", d, 0x18)[0] if key == b"RECN" else None
        out[nm] = (key, cells)
    return out
usa, eu = sys.argv[1], sys.argv[2]
st = collections.Counter(); odd = []
for d, _, fs in os.walk(os.path.join(eu, "data")):
    for f in fs:
        if not f.endswith(("_de","_es","_fr","_it","_en")) or ".lz" not in f or f.endswith((".mlz_de",)) : continue
        if ".mlz" in f or ".cbmg" in f: continue
        e = os.path.join(d, f); rel = os.path.relpath(e, eu)[:-3]
        u = os.path.join(usa, rel)
        if not os.path.exists(u): st["sans USA"] += 1; odd.append(("sans USA", rel)); continue
        try: a, b = narc(u), narc(e)
        except Exception as x: st["illisible"] += 1; odd.append(("illisible", f, str(x)[:40])); continue
        if a is None or b is None: st["pas NARC"] += 1; continue
        if a == b: st["même structure"] += 1
        else:
            st["structure différente"] += 1
            diffs = [(k, a.get(k), b.get(k)) for k in sorted(set(a) | set(b)) if a.get(k) != b.get(k)]
            odd.append((f, diffs[:4]))
print(st)
for o in odd[:40]: print(o)
