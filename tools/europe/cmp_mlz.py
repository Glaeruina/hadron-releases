import sys, os, collections, difflib
sys.path.insert(0, os.path.dirname(__file__))
import cmp_msg_lib as L

def lz10(b):
    assert b[0] == 0x10
    n = int.from_bytes(b[1:4], "little"); out = bytearray(); i = 4
    while len(out) < n:
        flags = b[i]; i += 1
        for k in range(8):
            if len(out) >= n: break
            if flags & (0x80 >> k):
                x = b[i] << 8 | b[i+1]; i += 2
                ln, d = (x >> 12) + 3, (x & 0xFFF) + 1
                for _ in range(ln): out.append(out[-d])
            else:
                out.append(b[i]); i += 1
    return bytes(out)

def msgs(p):
    b = lz10(open(p, "rb").read())
    tmp = p + ".tmp"
    return parse(b)

def parse(b):
    import struct
    at = 0x20; inf = dat = None
    for _ in range(struct.unpack_from("<I", b, 0xC)[0]):
        tag, size = b[at:at+4], struct.unpack_from("<I", b, at+4)[0]
        if tag == b"1FNI": inf = at
        elif tag == b"1TAD": dat = at + 8
        at += size
    count, entry = struct.unpack_from("<HH", b, inf + 8)
    r = []
    for i in range(count):
        off = struct.unpack_from("<I", b, inf + 0x10 + i*entry)[0]
        r.append(b[dat+off:b.index(b"\0", dat+off)])
    return b[0x10], r

if __name__ == '__main__':
  usa, eu = sys.argv[1], sys.argv[2]
  stats = collections.Counter(); bad = []
  for d, _, fs in os.walk(os.path.join(usa, "data/script2")):
      for f in fs:
          if not f.endswith(".mlz"): continue
          u = os.path.join(d, f); rel = os.path.relpath(u, usa)
          _, mu = msgs(u)
          for suf in ["", "_en", "_fr", "_de", "_es", "_it"]:
              e = os.path.join(eu, rel + suf)
              if not os.path.exists(e): stats["absent"+suf] += 1; continue
              enc, me = msgs(e)
              stats[f"enc{enc}"] += 1
              if len(me) == len(mu): stats["même compte"+suf] += 1
              else: bad.append((rel+suf, len(mu), len(me)))
  print(stats)
  print(len(bad), bad[:30])
