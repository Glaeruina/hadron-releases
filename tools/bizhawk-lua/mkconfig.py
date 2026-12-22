"""Copie de config.ini de BizHawk avec un dossier SaveRAM à soi (mémoire bizhawk-saveram-overwrite)."""
import hashlib
import json
import pathlib
import shutil
import sys

root = pathlib.Path(sys.argv[1]).resolve()  # BizHawk ne lit pas un chemin relatif : il reprendrait la sauvegarde du développeur
save_dir = root / "saveram"
save_dir.mkdir(parents=True, exist_ok=True)
src = pathlib.Path("C:/Emulators/BizHawk/NDS/SaveRAM/Custom Robo Arena (USA).SaveRAM")
# « play » : le développeur joue lui-même (film .bk2) depuis sa partie de référence, ses touches
# liées, le son et la vitesse normale ; seule l'horloge fixe reste (le film se rejoue à l'identique).
play = "play" in sys.argv[2:]
name = src.name
if play:
    src = pathlib.Path("rom/cra-usa.sav").resolve()
if "empty" not in sys.argv[2:]:
    shutil.copy2(src, save_dir / name)
print("sha1 développeur", hashlib.sha1(src.read_bytes()).hexdigest())
cfg = json.loads(pathlib.Path("C:/Emulators/BizHawk/config.ini").read_text(encoding="utf-8-sig"))
p = cfg["PathEntries"]
for e in (p["Paths"] if isinstance(p, dict) else p):
    if e.get("System") == "NDS" and e.get("Type") == "Save RAM":
        e["Path"] = str(save_dir).replace("\\", "/")
    elif e.get("System") == "NDS" and e.get("Type") == "Base":
        e["Path"] = "C:/Emulators/BizHawk/NDS"
# L'horloge de la DS part d'une date fixe (InitialTime) et avance avec l'émulation : avec l'heure
# du PC (UseRealTime), deux parties depuis l'allumage divergent (EXP-073 : un film rejoué
# perdait ses combats). « realtime » : l'heure du PC, pour les sauvegardes d'état faites avant ce
# réglage (Phase 11, explo-map.State), que BizHawk refuse de charger avec d'autres réglages.
cfg["CoreSyncSettings"]["BizHawk.Emulation.Cores.Consoles.Nintendo.NDS.NDS"]["UseRealTime"] = (
    "realtime" in sys.argv[2:])
# Les axes du stylet liés à la souris passent avant joypad.setanalog : on les délie.
for axis in () if play else ("Touch X", "Touch Y"):
    cfg["AllTrollersAnalog"]["NDS Controller"][axis]["Value"] = ""
# Aucune vraie commande du PC (manette, souris, clavier) ne doit atteindre le jeu pendant un
# relevé : toutes les touches de la DS déliées (seul le script les pose).
if not play:
    for button in cfg["AllTrollers"]["NDS Controller"]:
        cfg["AllTrollers"]["NDS Controller"][button] = ""
    cfg["AllTrollersAutoFire"]["NDS Controller"] = {}
# Un relevé n'a pas à suivre l'horloge : l'émulateur va aussi vite que le processeur le permet
# (chaque image reste la même ; seule l'attente entre deux images disparaît).
cfg["Unthrottled"] = not play
# EXP-073 : ni rembobinage (BizHawk range une sauvegarde d'état toutes les quelques images pour
# pouvoir revenir en arrière), ni son joué ; ce que calcule le jeu ne change pas. « sound » garde le
# son (screens_sound.py enregistre un WAV).
cfg["Rewind"]["Enabled"] = False
if not play and "sound" not in sys.argv[2:]:
    cfg["SoundEnabled"] = False
# développeur, 2026-12-07 : pas sur l'écran principal où il travaille). Les fenêtres de plusieurs
# relevés en parallèle s'y empilent.
if not play:
    cfg["MainWindowPosition"] = "2600, 40"
    # Leurs fenêtres d'outils suivent, à droite de BizHawk : la console Lua, puis les outils
    # externes (empreintes, couverture, son), rangés par le nom complet de leur classe.
    tools = cfg.setdefault("CommonToolSettings", {})
    for k, name in enumerate([
        "BizHawk.Client.EmuHawk.LuaConsole",
        "Hadron.Frames.FramesTool",
        "Hadron.Coverage.CoverageTool",
        "Hadron.Sound.SoundTool",
    ]):
        t = tools.setdefault(name, {"SaveWindowPosition": True, "TopMost": False,
                                    "FloatingWindow": True, "AutoLoad": False})
        t["SaveWindowPosition"] = True
        t["_wndx"], t["_wndy"] = 3200, 40 + 260 * k
(root / "config.ini").write_text(json.dumps(cfg, indent=2), encoding="utf-8-sig")
print(root / "config.ini")
