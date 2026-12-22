"""Compte les messages GSEM des fichiers msg/*.cbmg : USA, base Europe, chaque langue."""
import struct, sys, os

usa, eu = sys.argv[1], sys.argv[2]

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

for name in ["msg_system", "parts_name", "parts_info", "advice", "msg_credit", "msg_nameinput"]:
    rows = [("USA", os.path.join(usa, f"data/msg/{name}.cbmg"))]
    for suf in ["", "_en", "_fr", "_de", "_es", "_it"]:
        rows.append(("EU" + (suf or " base"), os.path.join(eu, f"data/msg/{name}.cbmg{suf}")))
    print("==", name)
    ref = None
    for label, p in rows:
        if not os.path.exists(p):
            print(f"  {label:8} absent")
            continue
        enc, entry, msgs = read(p)
        if ref is None:
            ref = msgs
        same = sum(1 for a, b in zip(ref, msgs) if a == b)
        ex = show(msgs[min(5, len(msgs) - 1)], enc)
        print(f"  {label:8} enc {enc} entrée {entry} : {len(msgs):4} messages, {same:4} identiques à USA ; ex [5] {ex!r}")
