"""Lit des données d'un overlay de l'ARM9 à une adresse de la mémoire (12.5, l'arcade).

Image : le code du jeu cite des tables (places de cellules, noms de fichiers) par leur adresse ;
ce script va les lire dans le fichier de l'overlay, là où le pseudo-C ne montre qu'un nom.

Usage, depuis la racine du dépôt :
    python -I tools/disasm/ovdata.py <overlay> <adresse hexa> <nombre> [w | h | b | s | p]
        w : mots de 32 bits signés (défaut), h : demi-mots signés, b : octets,
        s : <nombre> chaînes à la suite (alignées sur 4), p : <nombre> pointeurs vers des chaînes
Exemple : python -I tools/disasm/ovdata.py 3 02156708 31 p
"""

import re
import struct
import sys
from pathlib import Path

ROOT = Path("extracted/dsd/rom/arm9_overlays")


def main() -> None:
    overlay, address, count = int(sys.argv[1]), int(sys.argv[2], 16), int(sys.argv[3])
    kind = sys.argv[4] if len(sys.argv) > 4 else "w"
    # overlays.yaml, lu sans bibliothèque : le bloc « - id: N » et son « base_address ».
    table = (ROOT / "overlays.yaml").read_text(encoding="utf-8")
    block = re.search(rf"- id: {overlay}\n(.*?)(?=\n  - id:|\Z)", table, re.S).group(1)
    base = int(re.search(r"base_address: (\d+)", block).group(1))
    data = (ROOT / re.search(r"file_name: (\S+)", block).group(1)).read_bytes()

    def text(at: int) -> str:
        end = data.index(b"\0", at - base)
        return data[at - base : end].decode("latin-1")

    at = address - base
    if kind == "s":
        for _ in range(count):
            s = text(base + at)
            print(f"{base + at:08X} {s!r}")
            at = (at + len(s) + 4) & ~3
    elif kind == "p":
        for k in range(count):
            (p,) = struct.unpack_from("<I", data, at + 4 * k)
            print(f"{k:2} {p:08X} {text(p)!r}")
    else:
        size, code = {"w": (4, "<i"), "h": (2, "<h"), "b": (1, "<B")}[kind]
        values = [struct.unpack_from(code, data, at + size * k)[0] for k in range(count)]
        print(" ".join(str(v) for v in values))


main()
