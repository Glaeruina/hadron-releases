"""Le relevé du son des écrans (intermède « le son des écrans », 2026-11-30) : un seul passage.

Image : on rejoue les films de touches déjà faits en Phase 11 (carte, menus, Garage, titre,
démos), avec le micro du son (l'outil C# HadronSound : lignes s…, n…, a…) et un magnétophone
(le WAV de BizHawk). Aucune photo : les écrans sont déjà relevés.

Chaque film tourne dans son BizHawk, avec sa configuration et son dossier de sauvegardes à soi
(mkconfig.py : la sauvegarde du développeur n'est jamais touchée), plusieurs à la fois.
Sortie, par film, dans traces/sound_screens/<film>/ : screens.log (screens.lua), sound.log
(HadronSound), film.wav.

Usage (après `python -I tools/bizhawk-lua/check.py tools/bizhawk-lua/screens.lua`) :
    python -I tools/bizhawk-lua/screens_sound.py [instances] [film …]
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
MAP = "C:/Emulators/BizHawk/NDS/State/explo-map.State"
OUT = f"{ROOT}/traces/sound_screens"

# nom : (fichier de touches ou None, sauvegarde d'état ou None = allumage, images, sauvegarde)
FILMS = {
    "map_walk": ("map_walk", MAP, 2700, "dev"),
    "system": ("system", MAP, 2450, "dev"),
    "save": ("save", MAP, 1850, "dev"),
    "exit": ("exit", MAP, 1700, "dev"),
    "exit_save": ("exit_save", MAP, 1300, "dev"),
    "notes": ("notes", MAP, 3900, "dev"),
    "items": ("items", MAP, 2300, "dev"),
    "battle_data": ("battle_data", MAP, 5000, "dev"),
    "garage_menu": ("garage_menu", MAP, 4100, "dev"),
    "garage_customize": ("garage_customize", MAP, 6400, "dev"),
    "garage_test_fire": ("garage_test_fire", MAP, 7600, "dev"),
    "garage_data": ("garage_data", MAP, 8800, "dev"),
    "garage_polish": ("garage_polish", MAP, 9900, "dev"),
    "garage_diorama": ("garage_diorama", MAP, 13200, "dev"),
    "title": ("title", None, 6700, "dev"),
    "title_new": ("title_new", None, 1500, "empty"),
    "title_passages": ("title_passages", None, 4400, "dev"),
    # Depuis l'allumage, sans touche : combat 1, Garage 1, combat 2, film n° 3, Garage 2
    # (EXP-068 f-a : 1 303 → 17 900).
    "demos": (None, None, 18200, "dev"),
    # La boucle PNJ → combat → carte (EXP-070) : la victoire, puis la défaite (nos PV à 1).
    "npc_win": ("npc_win", MAP, 8400, "dev"),
    "npc_lose": ("npc_lose", MAP, 8400, "dev"),
    # *Quit* de l'écran d'avant-combat, sans combat (EXP-070, M6-a : les dépilements de la sortie).
    "npc_quit": ("npc_quit", MAP, 4200, "dev"),
    # Start dans le Garage d'avant-combat : le combat sans l'écran d'avant-combat (M6-a).
    "npc_garage_start": ("npc_garage_start", MAP, 3400, "dev"),
}

# Le script qui joue le film, quand ce n'est pas screens.lua (il l'appelle lui-même).
SCRIPTS = {"npc_lose": "npc_one_hp.lua"}


def launch(name):
    keys, state, frames, save = FILMS[name]
    out = f"{OUT}/{name}"
    cfg = f"{out}/cfg"
    os.makedirs(out, exist_ok=True)
    # La sauvegarde d'état de la carte date d'avant l'horloge fixe : elle demande l'heure du PC.
    subprocess.run([sys.executable, "-I", f"{ROOT}/tools/bizhawk-lua/mkconfig.py", cfg, "sound"]
                   + (["empty"] if save == "empty" else [])
                   + (["realtime"] if state == MAP else []), check=True, stdout=subprocess.DEVNULL)
    env = dict(os.environ, HADRON_OUT=out + "/", HADRON_FRAMES=str(frames), HADRON_WAV="1",
               HADRON_SOUND=f"{out}/sound.log", HADRON_SOUND_SCENE=name)
    if keys:
        env["HADRON_KEYS"] = f"{ROOT}/tools/bizhawk-lua/{keys}.keys"
    args = [f"--config={cfg}/config.ini", "--open-ext-tool-dll=HadronSound.dll",
            "--dump-type=wave", f"--dump-name={out}/film.wav", f"--dump-length={frames + 30}",
            "--dump-close"]
    if state:
        args.append(f"--load-state={state}")
    args += [f"--lua={ROOT}/tools/bizhawk-lua/{SCRIPTS.get(name, 'screens.lua')}", ROM]
    return emuhawk.popen(args, env=env)


def main(argv):
    count = int(argv[1]) if len(argv) > 1 else 6
    names = argv[2:] or list(FILMS)
    # Les plus longs d'abord : la file finit plus tôt.
    queue = sorted(names, key=lambda n: -FILMS[n][2])
    running, start = {}, time.time()
    while queue or running:
        while queue and len(running) < count:
            n = queue.pop(0)
            running[n] = (launch(n), time.time())
            print(f"lancé {n}", flush=True)
        for n, (p, t) in list(running.items()):
            if p.poll() is not None:
                print(f"fini {n} en {time.time() - t:.0f} s (code {p.returncode})", flush=True)
                del running[n]
        time.sleep(2)
    print(f"tout fini en {time.time() - start:.0f} s")


if __name__ == "__main__":
    main(sys.argv)
