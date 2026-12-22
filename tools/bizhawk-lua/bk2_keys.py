"""Un film BizHawk (.bk2) en fichier de touches (.keys, format de screens.lua).

Image : le .bk2 est une archive zip ; son « Input Log.txt » note les touches tenues à chaque image,
une ligne par image. On n'écrit que les changements, comme nos films faits à la main.

En vrai : la ligne k du journal (k = 0, 1…) est l'image k de screens.lua : BizHawk joue la ligne 0
avant le départ du script (compteur de l'émulateur à 1 au départ, comme avec --load-state), et
l'image n (compteur n + 1 à sa fin) prend la ligne n (sonde movie.getinput, 2026-12-06). La ligne 0
doit donc être vide : l'état de départ relevé (shop_releve.lua) est celui d'après elle.
Chaque ligne : « |  X,   Y, micro, lumière,TOUCHES| », les touches dans l'ordre de LogKey, « . »
relâchée, une lettre tenue. Le stylet (« Touch ») s'écrit « Touch@x@y » avec la position du moment
(Touch X, Touch Y).

Usage : python -I tools/bizhawk-lua/bk2_keys.py <film.bk2> <sortie.keys>
"""
import sys
import zipfile

film, out = sys.argv[1], sys.argv[2]
log = zipfile.ZipFile(film).read("Input Log.txt").decode().splitlines()
names = next(l for l in log if l.startswith("LogKey:")).removeprefix("LogKey:#").strip("|").split("|")
analogs = 4  # Touch X, Touch Y, Mic Volume, GBA Light Sensor
assert names[:analogs] == ["Touch X", "Touch Y", "Mic Volume", "GBA Light Sensor"], names
buttons = names[analogs:]
rows = [l for l in log if l.startswith("|")]
lines, last = [], None
for k, row in enumerate(rows):
    fields = row.strip("|").split(",")
    x, y = int(fields[0]), int(fields[1])
    flags = fields[analogs]
    assert len(flags) == len(buttons), row
    held = []
    for name, flag in zip(buttons, flags):
        if flag == ".":
            continue
        # Ni le couvercle, ni le micro, ni l'allumage : un film de boutique n'en a pas besoin.
        assert name in ("Up", "Down", "Left", "Right", "Start", "Select", "B", "A", "Y", "X", "L", "R", "Touch"), (k, name)
        held.append(f"Touch@{x}@{y}" if name == "Touch" else name)
    keys = ",".join(held)
    if k == 0:
        assert keys == "", "la ligne 0 est jouée avant le script : elle doit être vide"
    if keys != last:
        lines.append(f"{max(k, 1)};{keys}")
        last = keys
with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write(f"# {film.replace(chr(92), '/').split('/')[-1]} : {len(rows)} images (bk2_keys.py)\n")
    f.write("\n".join(lines) + "\n")
print(out, len(rows), "images,", len(lines), "changements")
