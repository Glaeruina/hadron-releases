"""Lance un relevé BizHawk en plusieurs instances parallèles (EXP-046, palier 2).

Image : au lieu d'un seul BizHawk qui filme toutes les fiches l'une après l'autre, on répartit
les fiches en N paquets et on lance N BizHawk en même temps, chacun avec son paquet (EXP-037 le
faisait déjà à la main : 5 instances, ≈ 1,1 Go chacune, 8 cœurs).

Chaque instance reçoit son propre script d'instance, écrit dans traces/bizhawk/parts/ :
    <VARIABLE> = { "bomb;bomb001", … }   ses fiches
    PART_NAME = "<préfixe>_<k>"          son nom (dossier du serveur Python, GPU3D_MATCH)
    dofile("<script du relevé>")
Le nom du script d'instance figure dans la ligne de commande de son EmuHawk : c'est ce qui
permet au serveur Python de gpu3d.lua de lire le bon EmuHawk (GPU3D_MATCH).

Usage :
    python -I tools/bizhawk-lua/parallel.py <script.lua> <instances> <fiche> [<fiche> …]
    python -I tools/bizhawk-lua/parallel.py <script.lua> <instances> --families bomb,pod
Options : --var NOM (variable des fiches, défaut PROJECTILE_SHEETS), --prefix (défaut
« part »), --no-fullscreen. Les fiches « famille;fiche » ; --families les prend dans
traces/shots/sheets.txt. Chaque script d'instance passe d'abord par check.py ; le lanceur
attend la fin de toutes les instances et donne la durée de chacune.

Notre outil : il n'écrit que dans traces/ (ignoré par git).
"""

import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import emuhawk  # noqa: E402  (BizHawk lancé sans prendre la main)

ROOT = "C:/hadron"
ROM = f"{ROOT}/rom/cra-usa.nds"
PARTS = f"{ROOT}/traces/bizhawk/parts"
CHECK = f"{ROOT}/tools/bizhawk-lua/check.py"


def main(argv):
    args = argv[1:]
    var, prefix, fullscreen = "PROJECTILE_SHEETS", "part", True
    families = None
    rest = []
    i = 0
    while i < len(args):
        if args[i] == "--var":
            var, i = args[i + 1], i + 2
        elif args[i] == "--prefix":
            prefix, i = args[i + 1], i + 2
        elif args[i] == "--families":
            families, i = args[i + 1].split(","), i + 2
        elif args[i] == "--no-fullscreen":
            fullscreen, i = False, i + 1
        else:
            rest.append(args[i])
            i += 1
    script, count, sheets = rest[0], int(rest[1]), rest[2:]
    if families:
        with open(f"{ROOT}/traces/shots/sheets.txt", encoding="utf-8") as f:
            sheets += [l.strip() for l in f if l.split(";")[0] in families]
    if not sheets:
        raise SystemExit("aucune fiche")
    script = os.path.abspath(script).replace("\\", "/")
    os.makedirs(PARTS, exist_ok=True)

    # Répartition tour à tour : chaque paquet mêle les familles (durées voisines).
    packs = [sheets[k::count] for k in range(count) if sheets[k::count]]
    parts = []
    for k, pack in enumerate(packs, 1):
        name = f"{prefix}_{k}"
        path = f"{PARTS}/{name}.lua"
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(f"-- Script d'instance écrit par tools/bizhawk-lua/parallel.py ({len(pack)} "
                    f"fiches).\n")
            f.write(f"{var} = {{ " + ", ".join(f'"{s}"' for s in pack) + " }\n")
            f.write(f'PART_NAME = "{name}"\n')
            f.write(f'dofile("{script}")\n')
        parts.append((name, path, pack))
    check = subprocess.run([sys.executable, "-I", CHECK] + [p for _, p, _ in parts])
    if check.returncode != 0:
        raise SystemExit("check.py a refusé un script d'instance")

    started = time.monotonic()
    running = []
    for name, path, pack in parts:
        cmd = (["--fullscreen"] if fullscreen else []) + [f"--lua={path}", ROM]
        # Chaque EmuHawk a sa propre console, cachée (CREATE_NO_WINDOW), et des entrées et
        # sorties vides : au premier essai (pilote du 2026-11-20), les instances partageaient
        # la console du lanceur, et le cmd.exe qui lance le serveur Python (gpu3d.lua) est
        # resté bloqué dans toutes sauf la première.
        running.append((name, len(pack), emuhawk.popen(
            cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)))
        print(f"{name} : {len(pack)} fiches, lancé", flush=True)
        time.sleep(2)  # décale les démarrages (chargement de la ROM, sauvegarde d'état)
    for name, n, proc in running:
        code = proc.wait()
        print(f"{name} : fini en {time.monotonic() - started:.0f} s (code {code})", flush=True)
    print(f"tout fini en {time.monotonic() - started:.0f} s")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
