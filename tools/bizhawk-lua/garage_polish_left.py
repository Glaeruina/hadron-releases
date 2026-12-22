"""Écrit garage_polish_left.keys : le film de l'établi (garage_polish.keys) joué en main gauche.

Image : un gaucher refait les mêmes gestes dans un miroir. À l'établi, le jeu échange les deux côtés
de la console (configuration 5 de GameKeyConfigTable) et pose les icônes et la flèche de sortie à
droite : chaque touche devient sa jumelle, et le stylet des icônes passe en 256 - x. Les
frottements, eux, visent le Robo, qui ne bouge pas.

Usage, depuis la racine du dépôt : python -I tools/bizhawk-lua/garage_polish_left.py
"""

TWINS = {"A": "Right", "B": "Down", "X": "Up", "Y": "Left", "L": "R"}
TWINS |= {twin: key for key, twin in TWINS.items()}
# Les images où l'établi est ouvert, et celles où le stylet vise une icône ou la flèche.
BENCH = [(1000, 8800), (9100, 9400)]
ICONS = [(1780, 1880), (8660, 8760)]


def inside(image, spans):
    return any(a <= image < b for a, b in spans)


def twin(image, key):
    if key.startswith("Touch@"):
        _, x, y = key.split("@")
        return f"Touch@{256 - int(x)}@{y}" if inside(image, ICONS) else key
    return TWINS.get(key, key) if inside(image, BENCH) else key


out = ["# Écrit par garage_polish_left.py : garage_polish.keys en main gauche (EXP-074, lot d)."]
for line in open("tools/bizhawk-lua/garage_polish.keys", encoding="utf-8"):
    line = line.rstrip()
    if not line or line.startswith("#"):
        continue
    image, keys = line.split(";")
    moved = ",".join(twin(int(image), k) for k in keys.split(",")) if keys else ""
    out.append(f"{image};{moved}")
with open("tools/bizhawk-lua/garage_polish_left.keys", "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(out) + "\n")
