"""Les paramètres que Ghidra n'a pas vus (outil du projet Hadron).

Image : une fonction qui lit un registre r1, r2 ou r3 avant de l'avoir écrit s'en sert comme
argument. Le décompilateur, lui, devine parfois moins de paramètres (souvent quand l'argument est
seulement transmis à une autre fonction) : le pseudo-C perd alors des valeurs aux appels.

Ce script lit le désassemblage annoté, cherche pour chaque fonction les registres r0 à r3 lus
avant d'être écrits (lecture en ligne droite depuis l'entrée, jusqu'au premier appel ou saut
inconditionnel), et compare au nombre de paramètres de son pseudo-C. Un registre transmis sans
être touché à la première fonction appelée (ou sautée) compte s'il est un de ses arguments : le
calcul est refait sur toutes les fonctions jusqu'à ce que plus rien ne change. Il écrit les candidats :
module;adresse;nom;Ghidra;lus;appelants.

Usage : python -I tools/disasm/arity.py extracted/disasm/annotated extracted/decomp
Ensuite, chaque candidat retenu va dans params.csv (le paramètre de rang le plus haut suffit :
ImportStructs.java ajoute ceux d'avant), et l'on refait le pseudo-C.
"""

import re
import sys
from pathlib import Path

FUNC = re.compile(r"^\s+func_(?:(ov\d{3})_)?([0-9a-f]{8}):")
TARGET = re.compile(r"func_(?:(ov\d{3})_)?([0-9a-f]{8})")
INSN = re.compile(r"^([0-9a-f]{8})\s+(\S+)\s*([^;]*)")
REG = re.compile(r"\b(r[0-3])\b")
CONDS = ("eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "hs", "lo")
# Ceux qui lisent leur premier opérande au lieu de l'écrire.
READS_FIRST = ("str", "cmp", "cmn", "tst", "teq", "stm", "push", "vstr")


def conditional(mnemonic):
    """Une instruction conditionnelle n'écrit pas toujours : elle ne « tue » pas son registre."""
    base = mnemonic.rstrip("s") if not mnemonic.startswith(("bls", "bcs")) else mnemonic
    return any(base.endswith(c) for c in CONDS) and not mnemonic.startswith(("teq", "bic"))


def read_registers(body, module):
    """Les registres r0 à r3 lus avant d'être écrits, en ligne droite depuis l'entrée ; et la
    première fonction appelée (ou sautée) avec les registres encore intacts à ce moment."""
    written, read = set(), set()
    for mnemonic, operands in body:
        m = mnemonic.split(".")[0]
        call = (m.startswith("bl") and not m.startswith("bls")) or m == "b"
        if call:
            # Un appel lit ses arguments déjà posés ; après lui, r0 à r3 sont perdus.
            t = TARGET.search(operands)
            if t:
                target = (t.group(1) or ("main" if module != "arm7" else module), t.group(2))
                intact = {f"r{k}" for k in range(4)} - written
                return read, (target, intact)
            return read, None
        if m == "bx" or (("pop" in m or m.startswith("ldm")) and "pc" in operands):
            break
        if m.startswith(("push", "stmdb", "stmfd")) and "sp" in operands:
            # Sauvegarde (souvent r3 seulement pour aligner la pile) : pas une lecture utile.
            continue
        regs = REG.findall(operands)
        if not regs:
            continue
        if m.startswith(READS_FIRST):
            sources, dest = regs, []
        elif m.startswith(("ldm", "pop")):
            # ldm rB, {liste} : lit la base, écrit la liste.
            base = operands.split(",")[0]
            sources = REG.findall(base)
            dest = REG.findall(operands[len(base):])
        elif m.startswith(("umull", "smull", "umlal", "smlal")):
            sources, dest = regs[2:], regs[:2]
            if m.startswith(("umlal", "smlal")):
                sources = regs
        else:
            first = operands.split(",")[0]
            dest = REG.findall(first)
            sources = REG.findall(operands[len(first):])
            if "!" in first:
                sources += dest
        for r in sources:
            if r not in written:
                read.add(r)
        if not conditional(m):
            written.update(dest)
    return read, None


def ghidra_count(c_file):
    """Le nombre de paramètres de la signature du pseudo-C (None si illisible)."""
    try:
        text = c_file.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    for line in text.splitlines():
        if line.startswith(("//", "/*", " ", "\t")) or "(" not in line:
            continue
        inside = line[line.index("(") + 1 :]
        inside = inside[: inside.rfind(")")] if ")" in inside else inside
        inside = inside.strip()
        if inside in ("", "void"):
            return 0
        return inside.count(",") + 1
    return None


def main():
    annotated, decomp = Path(sys.argv[1]), Path(sys.argv[2])
    callers = {}
    index = decomp / "index.txt"
    if index.exists():
        for line in index.read_text(encoding="utf-8", errors="replace").splitlines():
            f = line.split()
            m = re.search(r"appelée par (\d+)", line)
            if len(f) >= 3 and m:
                callers[(f[0], f[1])] = (f[2], int(m.group(1)))
    # Chaque fonction : ce qu'elle lit elle-même, et sa première fonction appelée.
    seen = {}
    for asm in sorted(annotated.glob("*.s")):
        current, body = None, []
        for line in asm.read_text(encoding="utf-8", errors="replace").splitlines() + [""]:
            f = FUNC.match(line)
            if f or not line:
                if current is not None:
                    seen[current] = read_registers(body, current[0])
                if f:
                    current, body = (f.group(1) or "main", f.group(2)), []
                continue
            i = INSN.match(line)
            if i and current:
                body.append((i.group(2), i.group(3).strip()))
    ghidra = {k: ghidra_count(decomp / k[0] / f"{k[1]}.c") for k in seen}
    arity = {k: max(int(r[1]) + 1 for r in read) if read else 0 for k, (read, _) in seen.items()}
    changed = True
    while changed:
        changed = False
        for k, (_, call) in seen.items():
            if call is None or call[0] not in arity:
                continue
            target, intact = call
            # Les arguments de la fonction appelée que celle-ci a laissés intacts.
            n = max(arity[target], ghidra.get(target) or 0)
            passed = [j + 1 for j in range(n) if f"r{j}" in intact]
            if passed and max(passed) > arity[k]:
                arity[k] = max(passed)
                changed = True
    found = []
    for k, used in arity.items():
        count = ghidra[k]
        if count is not None and used > count:
            name, n = callers.get(k, ("?", 0))
            found.append((n, k[0], k[1], name, count, used))
    found.sort(key=lambda x: -x[0])
    print("# module;adresse;nom;Ghidra;lus;appelants")
    for n, module, address, name, count, used in found:
        print(f"{module};{address};{name};{count};{used};{n}")


if __name__ == "__main__":
    main()
