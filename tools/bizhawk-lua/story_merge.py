"""12.4 (EXP-073) : les morceaux d'un relevé (story_releve.sh) mis bout à bout.

Les morceaux c0, c1… écrivent déjà dans la numérotation du film entier : les captures, s'il y en a, et les
dossiers des états 2D sont déplacés tels quels, les carnets (*.log) mis à la suite dans l'ordre
des morceaux. Les lignes « # » d'en-tête des morceaux suivants sont retirées, sauf les erreurs.
Différence connue avec un passage unique : une ligne écrite « à chaque changement » (GV, GD, GM,
US, B…) est réécrite au début de chaque morceau.

Usage : python -I tools/bizhawk-lua/story_merge.py <sortie de story_releve.sh> <dossier final>
"""
import pathlib
import shutil
import sys

src, dest = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
dest.mkdir(parents=True, exist_ok=True)
chunks = sorted((p for p in src.iterdir() if p.is_dir() and p.name.startswith("c")),
                key=lambda p: int(p.name[1:]))
logs = {}
for n, chunk in enumerate(chunks):
    out = chunk / "out"
    for item in sorted(out.iterdir()):
        if item.suffix == ".log":
            lines = item.read_text(encoding="utf-8", errors="replace").splitlines()
            if n > 0:
                lines = [l for l in lines if not l.startswith("#") or "ERREUR" in l]
            logs.setdefault(item.name, []).extend(lines)
        elif item.is_dir():
            if any(item.iterdir()):
                shutil.move(str(item), str(dest / item.name))
        else:
            shutil.move(str(item), str(dest / item.name))
# Les empreintes (frames.log de HadronFrames, lignes en \r\n) : une seule ligne par image, la
# première venue (l'image d'après une coupe peut être notée par les deux morceaux).
if "frames.log" in logs:
    seen, kept = set(), []
    for line in (l.rstrip("\r") for l in logs["frames.log"]):
        key = line.split(";")[1] if line.startswith("F;") else None
        if key is None or key not in seen:
            kept.append(line)
            if key is not None:
                seen.add(key)
    logs["frames.log"] = kept
for name, lines in logs.items():
    (dest / name).write_text("\n".join(lines) + "\n", encoding="utf-8")
print(f"{len(chunks)} morceaux, {len(list(dest.glob('*.png')))} captures, carnets : {', '.join(sorted(logs))}")
