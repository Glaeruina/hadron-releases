"""Écrit les films de touches de G6 (Diorama, EXP-067) au format de screens.lua.

Image : une partition. Chaque fonction ajoute des notes (touches tenues d'une image à une
autre) ; les glissements du stylet deviennent une place par image, comme garage_polish_keys.py.

    python -I tools/bizhawk-lua/garage_diorama_keys.py look3
"""
import math
import pathlib
import random
import sys

HERE = pathlib.Path(__file__).parent


class Film:
    def __init__(self, title):
        self.lines = [f"# {line}" for line in title]
        self.t = 0
        self.probes = []

    def comment(self, text):
        self.lines.append(f"# {text}")

    def wait(self, n):
        self.t += n

    def press(self, keys, hold=4, after=60):
        """Une touche (ou « L,Up » : tenues ensemble) tenue `hold` images, puis `after` images de repos."""
        self.lines.append(f"{self.t};{keys}")
        self.lines.append(f"{self.t + hold};")
        self.t += hold + after

    def drag(self, points, step=1, after=60, keys=""):
        """Le stylet posé sur chaque point, `step` images chacun, puis levé."""
        extra = f",{keys}" if keys else ""
        for x, y in points:
            self.lines.append(f"{self.t};Touch@{x}@{y}{extra}")
            self.t += step
        self.lines.append(f"{self.t};")
        self.t += after

    def tap(self, x, y, after=60):
        self.drag([(x, y)] * 4, after=after)

    def probe(self):
        """Un état 2D relevé juste avant la note suivante (l'écran posé)."""
        self.probes.append(self.t - 2)

    def write(self, name):
        path = HERE / f"{name}.keys"
        path.write_text("\n".join(self.lines) + "\n", encoding="utf-8")
        print(path, self.t)
        if self.probes:
            out = HERE.parent.parent / "traces/menus/garage" / f"probes_{name.removeprefix('garage_')}.txt"
            out.write_text(",".join(map(str, self.probes)), encoding="utf-8")
            print(out, len(self.probes))


def line(x0, y0, x1, y1, n):
    return [(round(x0 + (x1 - x0) * k / n), round(y0 + (y1 - y0) * k / n)) for k in range(n + 1)]


def enter_garage(f, entry_downs):
    f.comment("Le menu de la carte (X), A sur Garage ; la droite : la colonne Diorama.")
    f.t = 20
    f.press("X", 6, 174)
    f.press("A", 4, 396)
    f.press("Right", 4, 96)
    for _ in range(entry_downs):
        f.press("Down", 4, 96)
    f.press("A", 4, 296)


def look3():
    f = Film(["Phase 11, étape 11.3, Garage, G6 partie a (EXP-067) : troisième regard.",
              "garage_film.lua, sauvegarde du développeur, depuis explo-map.State.",
              "Pose Robo : glisser sur les pièces (POSE), TURN, PARTS, DIORAMA ; puis Change Diorama."])
    enter_garage(f, 1)
    f.comment("POSE : la tête, la poitrine, le gun, une jambe, glissés.")
    f.drag(line(128, 72, 128, 72, 10) + line(128, 72, 160, 72, 30), after=90)
    f.drag(line(128, 100, 128, 100, 10) + line(128, 100, 128, 60, 30), after=90)
    f.drag(line(160, 100, 160, 100, 10) + line(160, 100, 120, 130, 30), after=90)
    f.drag(line(118, 150, 118, 150, 10) + line(118, 150, 90, 150, 30), after=90)
    f.drag(line(60, 60, 60, 60, 10) + line(60, 60, 90, 90, 30), after=90)
    f.comment("X (les pièces), X ; R (onglet), R.")
    f.press("X", 4, 90)
    f.press("X", 4, 90)
    f.press("R", 4, 90)
    f.press("R", 4, 90)
    f.comment("TURN (le bouton à gauche), glisser sur l'écran, puis à droite.")
    f.tap(14, 48, 120)
    f.drag(line(128, 100, 128, 100, 10) + line(128, 100, 180, 100, 30), after=90)
    f.drag(line(240, 100, 240, 100, 10) + line(240, 100, 240, 60, 30), after=90)
    f.tap(230, 40, 90)
    f.tap(230, 70, 90)
    f.tap(230, 100, 90)
    f.comment("PARTS (le bouton à gauche), quatre boutons à essayer.")
    f.tap(14, 78, 120)
    f.tap(240, 40, 120)
    f.tap(240, 70, 120)
    f.tap(240, 100, 120)
    f.tap(240, 130, 120)
    f.comment("DIORAMA (en haut à droite), deux fois ; Select, B (la question) ; B (sortie).")
    f.tap(230, 8, 90)
    f.tap(230, 8, 90)
    f.press("Select", 4, 90)
    f.press("A", 4, 120)
    f.press("B", 4, 200)
    f.comment("Le menu : la question de sortie éventuelle, A ; puis Change Diorama.")
    f.press("A", 4, 200)
    f.press("Down", 4, 96)
    f.press("A", 4, 400)
    f.press("Down", 4, 90)
    f.press("Down", 4, 90)
    f.press("Right", 4, 90)
    f.press("Up", 4, 90)
    f.press("A", 4, 300)
    f.press("B", 4, 200)
    f.press("B", 4, 200)
    f.press("B", 4, 200)
    f.write("garage_diorama_look3")


def pose_drag(f, x, y, dx, dy, still=6, n=30, after=60):
    """Poser le stylet sur une pièce, l'y laisser, puis le glisser de (dx, dy)."""
    f.drag([(x, y)] * still + line(x, y, x + dx, y + dy, n), after=after)


def main():
    f = Film(["Phase 11, étape 11.3, Garage, G6 partie a (EXP-067) : le film de la colonne Diorama.",
              "Écrit par garage_diorama_keys.py ; garage_film.lua (HADRON_MAP=1), sauvegarde du",
              "développeur, depuis explo-map.State. View Diorama, Pose Robo (deux fois), Change",
              "Diorama, puis la carte."])
    enter_garage(f, 0)
    f.probe()

    f.comment("View Diorama : la croix, un appui puis tenue ; L + croix (hauteur) ; Y + croix.")
    for k in ("Right", "Left", "Up", "Down"):
        f.press(k, 4, 40)
    f.probe()
    for k, n in (("Right", 20), ("Left", 20), ("Up", 20), ("Down", 40), ("Up", 20), ("Up,Right", 15)):
        f.press(k, n, 40)
    f.probe()
    for k in ("L,Up", "L,Down", "L,Down"):
        f.press(k, 20, 40)
    f.probe()
    for k in ("Y,Right", "Y,Left", "Y,Up", "Y,Down", "Y,Down"):
        f.press(k, 20, 40)
    f.probe()
    f.comment("Le stylet sur l'écran du bas (Rotate), deux glissements.")
    f.drag([(128, 96)] * 4 + line(128, 96, 180, 96, 25), after=60)
    f.drag([(128, 96)] * 4 + line(128, 96, 128, 140, 25), after=60)
    f.probe()
    f.comment("A deux fois (icônes), X (View Robo), R, Start, L seul.")
    f.press("A", 4, 60)
    f.probe()
    f.press("A", 4, 60)
    f.press("X", 4, 90)
    f.probe()
    f.press("R", 4, 40)
    f.press("Start", 4, 40)
    f.press("L", 4, 40)
    f.comment("Select : la question ; la gauche (No), A ; Select, A (Yes).")
    f.press("Select", 4, 60)
    f.probe()
    f.press("Left", 4, 40)
    f.probe()
    f.press("A", 4, 90)
    f.press("Y,Right", 30, 40)
    f.press("Select", 4, 60)
    f.press("A", 4, 120)
    f.probe()
    f.comment("La limite de la caméra : le bas tenu (recul), puis la droite tenue ; Select, A.")
    f.press("Down", 150, 40)
    f.probe()
    f.press("Right", 120, 40)
    f.probe()
    f.press("L,Up", 120, 40)
    f.probe()
    f.press("Select", 4, 60)
    f.press("A", 4, 120)
    f.comment("B : le menu.")
    f.press("B", 4, 120)
    f.probe()

    f.comment("Pose Robo (le bas, A).")
    f.press("Down", 4, 60)
    f.press("A", 4, 296)
    f.probe()
    f.comment("POSE : chaque pièce glissée en largeur puis en hauteur.")
    for x, y in ((126, 70), (128, 100), (165, 100), (95, 105), (128, 125), (118, 150), (140, 150),
                 (115, 172)):
        pose_drag(f, x, y, 30, 0)
        pose_drag(f, x, y, 0, -25)
    f.probe()
    f.comment("Un toucher sans glisser ; un toucher dans le vide.")
    f.tap(128, 100, 60)
    f.tap(40, 40, 60)
    f.probe()
    f.comment("A (icônes) deux fois ; la croix et L + croix (caméra).")
    f.press("A", 4, 60)
    f.probe()
    f.press("A", 4, 60)
    f.press("Right", 20, 40)
    f.press("L,Up", 15, 40)
    f.press("L,Right", 4, 40)
    f.press("L,Left", 4, 40)
    f.probe()
    f.comment("R : l'onglet General, R ; X : les pièces de base, glisser, X.")
    f.press("R", 4, 60)
    f.probe()
    f.press("R", 4, 60)
    f.press("X", 4, 200)
    f.probe()
    pose_drag(f, 128, 100, 20, 20)
    f.press("X", 4, 200)
    f.probe()
    f.comment("Select : la question de la pose ; la gauche (No), A.")
    f.press("Select", 4, 60)
    f.probe()
    f.press("Left", 4, 40)
    f.press("A", 4, 90)
    f.comment("DIORAMA : trois fois (Off, Tran, On).")
    for _ in range(3):
        f.tap(245, 9, 90)
        f.probe()
    f.comment("TURN : tourner en largeur, en hauteur ; la jauge ; les trois points.")
    f.tap(14, 48, 120)
    f.probe()
    f.drag([(128, 96)] * 6 + line(128, 96, 190, 96, 30), after=60)
    f.drag([(128, 96)] * 6 + line(128, 96, 128, 50, 30), after=60)
    f.probe()
    f.drag([(240, 100)] * 6 + line(240, 100, 240, 50, 30), after=60)
    f.drag([(240, 60)] * 6 + line(240, 60, 240, 150, 40), after=60)
    f.probe()
    for x in (216, 240, 192):
        f.tap(x, 181, 150)
        f.probe()
    f.comment("PARTS : les quatre boutons, deux fois chacun.")
    f.tap(14, 78, 120)
    f.probe()
    for x in (62, 118, 172, 228):
        f.tap(x, 181, 150)
        f.probe()
        f.tap(x, 181, 90)
    f.comment("POSE encore, deux glissements ; B : le menu.")
    f.tap(14, 16, 120)
    pose_drag(f, 165, 100, -30, 20)
    pose_drag(f, 126, 70, 0, 25)
    f.probe()
    f.press("B", 4, 120)
    f.probe()

    f.comment("Pose Robo rouvert (A) : la pose gardée ; Select, A (Yes) ; un glissement ; la flèche.")
    f.press("A", 4, 296)
    f.probe()
    f.press("Select", 4, 60)
    f.press("A", 4, 120)
    f.probe()
    pose_drag(f, 165, 100, 0, -30)
    f.probe()
    f.tap(14, 176, 120)
    f.probe()

    f.comment("Change Diorama (le bas, A) : la liste ; le bas deux fois, A ; B ; View Diorama.")
    f.press("Down", 4, 60)
    f.press("A", 4, 396)
    f.probe()
    f.press("Down", 4, 60)
    f.probe()
    f.press("Down", 4, 60)
    f.press("Right", 4, 60)
    f.probe()
    f.press("Left", 4, 60)
    f.comment("B : le menu sans changer ; A rouvre la liste, A choisit (le menu revient aussitôt).")
    f.press("B", 4, 300)
    f.probe()
    f.press("A", 4, 396)
    f.press("A", 4, 300)
    f.probe()
    f.press("Up", 4, 60)
    f.press("Up", 4, 60)
    f.press("A", 4, 296)
    f.probe()
    f.press("B", 4, 120)
    f.comment("B : la carte.")
    f.press("B", 4, 300)
    f.probe()
    f.write("garage_diorama")


def dioramas():
    f = Film(["Phase 11, étape 11.3, Garage, G6 partie a (EXP-067) : Change Diorama, tous possédés.",
              "Écrit par garage_diorama_keys.py ; garage_film.lua, HADRON_DIORAMAS=1 (mémoire de",
              "l'émulateur seulement) et HADRON_MAP=1, sauvegarde du développeur, explo-map.State."])
    enter_garage(f, 2)
    f.probe()
    f.comment("La liste : le bas jusqu'à la page 2, le haut, la droite ×3, la gauche.")
    for k in ("Down", "Down", "Down", "Down", "Down"):
        f.press(k, 4, 80)
    f.probe()
    f.press("Up", 4, 80)
    f.probe()
    for k in ("Right", "Right", "Right", "Left"):
        f.press(k, 4, 80)
    f.probe()
    f.comment("Le bas tenu (répétition), la droite tenue.")
    f.press("Down", 60, 80)
    f.probe()
    f.press("Right", 90, 80)
    f.probe()
    f.comment("Les flèches touchées, une ligne touchée ; Back touché (sans changer).")
    f.tap(12, 93, 100)
    f.probe()
    f.tap(244, 93, 100)
    f.tap(128, 93, 100)
    f.probe()
    f.tap(115, 178, 300)
    f.probe()
    f.comment("Rouvert : la page 2, Secret Base (A).")
    f.press("A", 4, 396)
    f.press("Right", 4, 80)
    f.press("A", 4, 300)
    f.probe()
    f.comment("View Diorama dans Secret Base : la croix, L + croix ; B.")
    f.press("Up", 4, 60)
    f.press("Up", 4, 60)
    f.press("A", 4, 296)
    f.probe()
    f.press("Right", 30, 40)
    f.press("L,Up", 20, 40)
    f.press("Down", 30, 40)
    f.probe()
    f.press("B", 4, 120)
    f.comment("Pose Robo : TURN, les trois points ; DIORAMA ×3 ; la flèche.")
    f.press("Down", 4, 60)
    f.press("A", 4, 296)
    f.probe()
    f.tap(14, 48, 120)
    for x in (216, 240, 192):
        f.tap(x, 181, 150)
        f.probe()
    for _ in range(3):
        f.tap(245, 9, 90)
        f.probe()
    f.tap(14, 176, 120)
    f.comment("Change Diorama : la page 4, la 3e ligne, Confirm touché.")
    f.press("Down", 4, 60)
    f.press("A", 4, 396)
    for k in ("Right", "Right", "Right", "Down", "Down"):
        f.press(k, 4, 80)
    f.probe()
    f.tap(205, 178, 300)
    f.probe()
    f.comment("View Diorama : un regard ; B ; la dernière page (gauche depuis la 1re), A ; B, B.")
    f.press("Up", 4, 60)
    f.press("Up", 4, 60)
    f.press("A", 4, 296)
    f.probe()
    f.press("Y,Right", 40, 40)
    f.probe()
    f.press("B", 4, 120)
    f.press("Down", 4, 60)
    f.press("Down", 4, 60)
    f.press("A", 4, 396)
    f.press("Left", 4, 80)
    f.probe()
    f.press("Up", 4, 80)
    f.press("A", 4, 300)
    f.probe()
    f.press("B", 4, 300)
    f.probe()
    f.write("garage_diorama_list")


def pose():
    f = Film(["Phase 11, étape 11.3, Garage, G6 partie a (EXP-067) : Pose Robo, TURN, PARTS, DIORAMA.",
              "Écrit par garage_diorama_keys.py ; garage_film.lua (HADRON_MAP=1), sauvegarde du",
              "développeur, depuis explo-map.State. La pose gardée : la fiche d'équipement écrite."])
    enter_garage(f, 1)
    f.probe()
    f.comment("POSE : six pièces glissées.")
    for x, y, dx, dy in ((126, 70, 25, 0), (165, 100, -20, 25), (95, 105, 0, -25),
                         (118, 150, 25, 0), (140, 150, 0, 20), (128, 100, 20, 0)):
        pose_drag(f, x, y, dx, dy)
    f.probe()
    f.comment("DIORAMA : trois fois (OFF, transparent, ON).")
    for _ in range(3):
        f.tap(245, 9, 90)
        f.probe()
    f.comment("TURN : tourner en largeur, en hauteur ; la jauge ; les trois points.")
    f.tap(14, 48, 120)
    f.probe()
    f.drag([(128, 96)] * 6 + line(128, 96, 190, 96, 30), after=60)
    f.drag([(128, 96)] * 6 + line(128, 96, 128, 60, 30), after=60)
    f.probe()
    f.drag([(240, 100)] * 6 + line(240, 100, 240, 50, 30), after=60)
    f.drag([(240, 60)] * 6 + line(240, 60, 240, 120, 40), after=60)
    f.probe()
    for x in (216, 240, 192, 216):
        f.tap(x, 181, 150)
        f.probe()
    f.comment("R (General), R ; la croix et L + croix en TURN.")
    f.press("R", 4, 60)
    f.probe()
    f.press("R", 4, 60)
    f.press("Left", 20, 40)
    f.press("L,Down", 15, 40)
    f.comment("DIORAMA OFF en TURN (les points cachés), puis ON.")
    f.tap(245, 9, 90)
    f.probe()
    f.tap(245, 9, 90)
    f.tap(245, 9, 90)
    f.comment("PARTS : les quatre boutons, deux fois chacun, puis une fois (pièces ouvertes).")
    f.tap(14, 78, 120)
    f.probe()
    for x in (62, 118, 172, 228):
        f.tap(x, 181, 150)
        f.probe()
        f.tap(x, 181, 90)
    for x in (62, 118, 172, 228):
        f.tap(x, 181, 150)
    f.probe()
    f.comment("POSE : X (pièces de base), un glissement, X ; deux glissements ; B ; B (la carte).")
    f.tap(14, 16, 120)
    f.press("X", 4, 200)
    f.probe()
    pose_drag(f, 128, 100, 0, 20)
    f.press("X", 4, 200)
    pose_drag(f, 165, 100, 0, -25)
    pose_drag(f, 126, 70, -20, 0)
    f.probe()
    f.press("B", 4, 200)
    f.probe()
    f.press("B", 4, 300)
    f.probe()
    f.write("garage_diorama_pose")


def look_list():
    f = Film(["Phase 11, étape 11.3, Garage, G6 partie a (EXP-067) : regard sur Change Diorama.",
              "garage_film.lua, HADRON_DIORAMAS=1 (dioramas possédés, mémoire seulement)."])
    enter_garage(f, 2)
    for k in ("Down", "Down", "Down", "Down", "Down", "Right", "Right", "Left", "Up"):
        f.press(k, 4, 80)
    f.press("A", 4, 300)
    f.press("Down", 4, 100)
    f.press("A", 4, 300)
    f.press("B", 4, 300)
    f.press("Up", 4, 60)
    f.press("Up", 4, 60)
    f.press("A", 4, 300)
    f.press("B", 4, 200)
    f.write("garage_diorama_look_list")


def drawers():
    f = Film(["M6-c0, lot d (EXP-074) : la fiche entière d'un tiroir (pose, caméra, diorama, place, sens).",
              "Écrit par garage_diorama_keys.py ; garage_film.lua, HADRON_DIORAMAS=1 et HADRON_MAP=1,",
              "sauvegarde du développeur, depuis explo-map.State."])
    enter_garage(f, 1)
    f.comment("Pose Robo : deux pièces glissées, la caméra, TURN (le point 2, la jauge), PARTS (le gun) ; B.")
    pose_drag(f, 126, 70, 25, 0)
    pose_drag(f, 165, 100, -20, 25)
    f.press("Left", 20, 40)
    f.press("L,Down", 15, 40)
    f.tap(14, 48, 120)
    f.tap(216, 181, 150)
    f.drag([(240, 100)] * 6 + line(240, 100, 240, 60, 30), after=60)
    f.tap(14, 78, 120)
    f.tap(62, 181, 150)
    f.press("B", 4, 200)
    f.comment("Change Diorama : la page 2, la 3e ligne, A.")
    f.press("Down", 4, 60)
    f.press("A", 4, 396)
    for k in ("Right", "Down", "Down"):
        f.press(k, 4, 80)
    f.press("A", 4, 300)
    f.comment("Load/Save : Save, le tiroir 1, Start, A (Yes).")
    for k in ("Right", "Right", "Down"):
        f.press(k, 4, 60)
    f.press("A", 4, 200)
    f.press("A", 4, 200)
    f.press("Start", 4, 100)
    f.press("A", 4, 300)
    f.comment("Un autre diorama ; la pose et la caméra remises à zéro (Select, A).")
    f.press("Left", 4, 60)
    f.press("Left", 4, 60)
    f.press("Down", 4, 60)
    f.press("Down", 4, 60)
    f.press("A", 4, 396)
    f.press("Left", 4, 80)
    f.press("A", 4, 300)
    f.press("Up", 4, 60)
    f.press("A", 4, 300)
    f.press("Select", 4, 120)
    f.press("A", 4, 120)
    f.press("B", 4, 200)
    f.comment("Load : les aperçus des tiroirs 1, 2, 1 ; B ; puis le tiroir 1 chargé.")
    f.press("Right", 4, 60)
    f.press("Right", 4, 60)
    f.press("A", 4, 250)
    f.press("Down", 4, 150)
    f.press("Up", 4, 150)
    f.press("B", 4, 250)
    f.press("A", 4, 250)
    f.press("A", 4, 100)
    f.press("A", 4, 300)
    f.comment("B (la carte) ; le Garage rouvert : la fiche rangée ; View Diorama ; une liste ; B.")
    f.press("B", 4, 400)
    f.press("X", 6, 180)
    f.press("A", 4, 400)
    f.press("Right", 4, 100)
    f.press("A", 4, 200)
    f.press("Right", 30, 60)
    f.press("B", 4, 200)
    f.press("Left", 4, 60)
    f.press("Down", 4, 60)
    f.press("A", 4, 300)
    f.press("B", 4, 300)
    f.press("B", 4, 300)
    f.write("garage_drawers")


def limits(name, seeds):
    """Les membres poussés contre le corps : des gestes tirés au sort (graines choisies dans notre
    simulation pour passer par chaque branche de PoseJointLimitSolve), la pose remise à zéro tous
    les douze."""
    f = Film(["M6-c0, lot f (EXP-074) : la contrainte des membres (PoseJointConstrain).",
              "Écrit par garage_diorama_keys.py ; garage_film.lua (HADRON_MAP=1), sauvegarde du",
              f"développeur, depuis explo-map.State. Gestes tirés au sort, graines {seeds}."])
    enter_garage(f, 1)
    for seed in seeds:
        r = random.Random(seed)
        for i in range(96):
            if i % 12 == 0:
                f.press("Select", 4, 50)
                f.press("A", 4, 70)
            if r.random() < 0.35:
                f.press(r.choice(["Right", "Left", "Right", "Left", "Up", "Down"]), r.choice([15, 30, 45]), 20)
            x = r.choice([r.randint(80, 112), r.randint(148, 180)]) if r.random() < 0.7 else r.randint(105, 150)
            y = r.randint(80, 165)
            a = r.random() * 2 * math.pi
            d = r.randint(40, 90)
            pose_drag(f, x, y, round(d * math.cos(a)), round(d * math.sin(a)), still=4, n=30, after=8)
    f.comment("TURN, puis deux gestes : les rotules reposées ; B, B (la carte).")
    f.tap(14, 48, 120)
    f.drag([(128, 96)] * 6 + line(128, 96, 190, 70, 30), after=60)
    f.tap(14, 16, 120)
    for x, y, dx, dy in ((112, 150, 60, 0), (145, 150, -60, 0), (95, 105, 60, 0), (165, 100, -60, 0)):
        pose_drag(f, x, y, dx, dy, after=8)
    f.wait(60)
    f.press("B", 4, 200)
    f.press("B", 4, 300)
    f.write(name)


SPECIAL = (16, 112)


def special():
    f = Film(["M6-c0, lot f (EXP-074) : la pose spéciale (GarageDelayedSpecialPose), LT_01.",
              "Écrit par garage_diorama_keys.py ; garage_film.lua, HADRON_UNLOCK=1 et HADRON_MAP=1,",
              "sauvegarde du développeur, depuis explo-map.State."])
    f.t = 20
    f.press("X", 6, 174)
    f.press("A", 4, 296)
    f.comment("Customize, le corps : l'onglet d'avant le premier (LT), A : LT_01 porté.")
    f.press("A", 4, 200)
    f.press("Left", 4, 120)
    f.press("A", 4, 400)
    f.comment("Pose Robo : la pose spéciale touchée, puis touchée encore : le retour.")
    f.press("Right", 4, 96)
    f.press("Down", 4, 96)
    f.press("A", 4, 296)
    f.tap(*SPECIAL, 120)
    f.tap(*SPECIAL, 120)
    f.comment("Un geste, la pose spéciale ; pendant elle : un geste, la caméra, TURN, PARTS, DIORAMA.")
    pose_drag(f, 126, 70, 25, 0)
    pose_drag(f, 165, 100, -20, 25)
    f.tap(*SPECIAL, 120)
    pose_drag(f, 128, 110, 30, 0)
    f.press("Right", 20, 40)
    f.tap(14, 48, 120)
    f.drag([(128, 96)] * 6 + line(128, 96, 190, 80, 30), after=60)
    f.tap(216, 181, 150)
    f.drag([(240, 100)] * 6 + line(240, 100, 240, 60, 30), after=60)
    f.tap(14, 78, 120)
    f.tap(62, 181, 150)
    f.tap(228, 181, 150)
    for _ in range(3):
        f.tap(245, 9, 90)
    f.comment("POSE : X (les pièces de base), X ; A (icônes) deux fois ; Reset pose (Yes).")
    f.tap(14, 16, 120)
    f.press("X", 4, 250)
    f.press("X", 4, 250)
    f.press("A", 4, 60)
    f.press("A", 4, 60)
    f.press("Select", 4, 60)
    f.press("A", 4, 150)
    f.comment("Le retour, la main posée aussitôt ; la pose spéciale, B tout de suite (le menu).")
    f.tap(*SPECIAL, 4)
    f.drag([(128, 100)] * 30 + line(128, 100, 160, 100, 60), after=200)
    f.tap(*SPECIAL, 120)
    f.press("B", 4, 300)
    f.comment("View Diorama, X ; la liste des dioramas ; une liste de pièces ; Polish Robo.")
    f.press("Up", 4, 96)
    f.press("A", 4, 200)
    f.press("X", 4, 120)
    f.press("B", 4, 200)
    f.press("Up", 4, 96)
    f.press("A", 4, 396)
    f.press("B", 4, 300)
    f.press("Left", 4, 96)
    f.press("Down", 4, 96)
    f.press("A", 4, 300)
    f.press("B", 4, 300)
    f.press("Right", 4, 96)
    f.press("Right", 4, 96)
    f.press("A", 4, 300)
    f.press("B", 4, 60)
    f.press("B", 4, 300)
    f.comment("La carte, puis le Garage rouvert sur la pose spéciale ; Pose Robo, le retour ; la pose")
    f.comment("spéciale encore, puis un autre corps (LT_02) : le drapeau tombe ; la carte.")
    f.press("B", 4, 400)
    f.press("X", 6, 180)
    f.press("A", 4, 500)
    f.press("Right", 4, 96)
    f.press("Down", 4, 96)
    f.press("A", 4, 296)
    f.tap(*SPECIAL, 120)
    f.tap(*SPECIAL, 120)
    f.press("B", 4, 200)
    f.press("Left", 4, 96)
    f.press("A", 4, 300)
    f.press("Down", 4, 150)
    f.press("A", 4, 500)
    f.press("B", 4, 400)
    f.write("garage_special")


def special_jm():
    f = Film(["M6-c0, lot f (EXP-074) : la pose spéciale de SP_03 (squelette JM), et les tiroirs.",
              "Écrit par garage_diorama_keys.py ; garage_film.lua, HADRON_OWN=48 (SP_03 possédé) et",
              "HADRON_MAP=1, sauvegarde du développeur, depuis explo-map.State."])
    f.t = 20
    f.press("X", 6, 174)
    f.press("A", 4, 296)
    f.comment("Customize, le corps : l'onglet d'avant le premier (SP_03), A.")
    f.press("A", 4, 200)
    f.press("Left", 4, 120)
    f.press("A", 4, 400)
    f.comment("Pose Robo : la pose spéciale, la caméra, TURN ; le retour ; un geste ; la pose, B.")
    f.press("Right", 4, 96)
    f.press("Down", 4, 96)
    f.press("A", 4, 296)
    f.tap(*SPECIAL, 120)
    f.press("Right", 30, 40)
    f.tap(14, 48, 120)
    f.drag([(128, 96)] * 6 + line(128, 96, 170, 70, 30), after=60)
    f.tap(14, 16, 120)
    f.tap(*SPECIAL, 120)
    pose_drag(f, 128, 100, 25, 10)
    f.tap(*SPECIAL, 120)
    f.press("B", 4, 200)
    f.comment("Save, le tiroir 1, Start, A (Yes) ; puis le retour à la pose, B.")
    for k in ("Right", "Right", "Down"):
        f.press(k, 4, 60)
    f.press("A", 4, 200)
    f.press("A", 4, 200)
    f.press("Start", 4, 100)
    f.press("A", 4, 300)
    f.press("Left", 4, 60)
    f.press("Left", 4, 60)
    f.press("Down", 4, 60)
    f.press("A", 4, 296)
    f.tap(*SPECIAL, 120)
    f.press("B", 4, 200)
    f.comment("Load : l'aperçu du tiroir 1 (la pose spéciale), B ; puis le tiroir 1 chargé ; B.")
    f.press("Right", 4, 60)
    f.press("Right", 4, 60)
    f.press("Up", 4, 60)
    f.press("A", 4, 250)
    f.press("Down", 4, 150)
    f.press("Up", 4, 150)
    f.press("B", 4, 250)
    f.press("A", 4, 250)
    f.press("A", 4, 100)
    f.press("A", 4, 300)
    f.press("B", 4, 400)
    f.write("garage_special_jm")


if __name__ == "__main__":
    {"look3": look3, "main": main, "look_list": look_list, "dioramas": dioramas,
     "pose": pose, "drawers": drawers, "special": special, "special_jm": special_jm,
     "limits_a": lambda: limits("garage_limits_a", (4, 2)),
     "limits_b": lambda: limits("garage_limits_b", (1, 3, 8))}[sys.argv[1]]()
