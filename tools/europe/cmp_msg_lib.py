"""Compte les messages GSEM des fichiers msg/*.cbmg : USA, base Europe, chaque langue."""
import struct, sys, os



def read(p):
    b = open(p, "rb").read()
    assert b[:8] == b"GSEM1gmb", p
    enc = b[0x10]
    at, inf, dat = 0x20, None, None
    for _ in range(struct.unpack_from("<I", b, 0xC)[0]):
        tag, size = b[at:at + 4], struct.unpack_from("<I", b, at + 4)[0]
        if tag == b"1FNI":
            inf = (at, size)
        elif tag == b"1TAD":
            dat = at + 8
        at += size
    a, size = inf
    count, entry = struct.unpack_from("<HH", b, a + 8)
    msgs = []
    for i in range(count):
        off = struct.unpack_from("<I", b, a + 0x10 + i * entry)[0]
        end = b.index(b"\0", dat + off)
        msgs.append(b[dat + off:end])
    return enc, entry, msgs

def show(m, enc):
    return m.decode("cp1252" if enc == 1 else "shift_jis", "replace").replace("\x1a", "¤")[:70]

