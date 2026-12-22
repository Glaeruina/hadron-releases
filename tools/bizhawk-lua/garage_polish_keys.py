"""Écrit les films de Polish Robo (G5 a, EXP-067) : garage_polish.keys (sauvegarde du
développeur, chiffon Normal), garage_polish_cloths.keys (chiffons Super et Dirty donnés en mémoire)
et garage_polish_list.keys (Polish ouvert par L ou le bouton depuis les listes de Customize).
Imprime pour chacun les images des états 2D (HADRON_PROBE)."""
import sys


# Les voisines de chaque tache, relevées (lignes J de garage.log, G5 a) : droite, haut-droite,
# haut, haut-gauche, gauche, bas-gauche, bas, bas-droite ; None : aucune.
NEIGHBOURS = {
    0: [3, None, None, None, 5, 5, 1, 3], 1: [3, 3, 0, 5, 5, 6, 2, 4],
    2: [4, 3, 1, 5, 6, 9, 7, 7], 3: [11, None, 0, 0, 1, 1, 4, None],
    4: [11, None, 3, 1, 7, 8, None, None], 5: [1, 0, 0, None, 11, None, 6, 1],
    6: [9, 1, 5, None, 11, None, None, 10], 7: [4, 4, 2, 2, 9, 10, 8, None],
    8: [None, 4, 7, 9, 10, None, None, None], 9: [7, 2, 2, 6, 6, None, 10, 8],
    10: [8, 7, 9, 6, None, None, None, None], 11: [5, None, None, None, 3, None, None, None],
}
KEYS = ["Right", "Up,Right", "Up", "Up,Left", "Left", "Down,Left", "Down", "Down,Right"]


def clean_route(start):
    """Le trajet qui passe par les 12 taches : (touche, tache) ; la plus proche non visitée."""
    seen, at, route = {start}, start, [(None, start)]
    while len(seen) < 12:
        prev, queue = {at: None}, [at]
        while queue:
            s = queue.pop(0)
            if s not in seen:
                break
            for k, n in enumerate(NEIGHBOURS[s]):
                if n is not None and n not in prev:
                    prev[n] = (s, k)
                    queue.append(n)
        path = []
        while prev[s] is not None:
            s0, k = prev[s]
            path.append((KEYS[k], s))
            s = s0
        for step in reversed(path):
            route.append(step)
            seen.add(step[1])
        at = route[-1][1]
    return route


class Film:
    def __init__(self, title):
        self.out = [f"# {line}" for line in title]
        self.f = 0
        self.probes = []

    def k(self, frame, keys=""):
        self.out.append(f"{frame};{keys}")

    def note(self, text):
        self.out.append("# " + text)

    def press(self, key, gap=60, hold=4, probe=False):
        self.k(self.f, key)
        self.k(self.f + hold)
        if probe:
            self.probes.append(self.f + gap - 2)
        self.f += gap

    def hold(self, key, n, gap=60):
        self.k(self.f, key)
        self.k(self.f + n)
        self.f += n + gap

    def rub(self, x0, x1, y0, y1, step=3, rows=8, gap=60, probe=True):
        """Frotte en zigzag, une place du stylet par image."""
        y = y0
        half = None
        for r in range(rows):
            xs = range(x0, x1 + 1, step) if r % 2 == 0 else range(x1, x0 - 1, -step)
            for x in xs:
                self.k(self.f, f"Touch@{x}@{y}")
                self.f += 1
            if r == rows // 2:
                half = self.f
            y += (y1 - y0) // max(rows - 1, 1)
        self.k(self.f)
        if probe:
            self.probes.append(half)
            self.probes.append(self.f + gap - 2)
        self.f += gap

    def open_polish(self):
        self.note("La carte (X), A sur Garage, la colonne Polish (droite ×2), A sur Polish Robo.")
        self.k(20, "X"); self.k(26)
        self.k(200, "A"); self.k(204)
        self.k(600, "Right"); self.k(604)
        self.k(660, "Right"); self.k(664)
        self.k(900, "A"); self.k(904)
        self.probes += [880, 1198]
        self.f = 1200

    def write(self, path):
        open(path, "w", encoding="utf-8", newline="\n").write("\n".join(self.out) + "\n")
        print(path, "fin", self.f, "états", ",".join(map(str, self.probes)))


main = Film([
    "Phase 11, étape 11.3, Garage, G5 partie a (EXP-067) : le film de Polish Robo, sauvegarde du",
    "développeur (chiffon Normal seul). garage_film.lua ; format de screens.lua ; depuis",
    "explo-map.State. Écrit par un petit script (les frottements : une place du stylet par image).",
])
main.open_polish()
main.note("1. Vue d'ensemble : chaque touche (rien attendu), le fond, l'icône du chiffon ; A, B.")
for key in ["Up", "Down", "Left", "Right", "L", "R", "X", "Y", "Select", "Start"]:
    main.press(key)
main.press("Touch@240@10")
main.press("Touch@16@16", probe=True)
main.press("A", 120, probe=True)
main.press("B", 150, probe=True)
main.note("2. La tête touchée : le gros plan. La croix : droite tenue, puis chaque tache une à une.")
main.press("Touch@128@25", 120, probe=True)
main.hold("Right", 150)
main.probes.append(main.f - 2)
for key in ["Left", "Down", "Up,Right", "Down,Left"]:
    main.press(key, 70, probe=True)
main.note("Les huit flèches du bord (une flèche sans voisine n'est pas là).")
for xy in ["128@10", "248@96", "128@182", "8@96", "248@10", "8@10", "8@182", "248@182"]:
    main.press("Touch@" + xy, 70, probe=True)
main.note("Gros plan : A, X, Y, R, Select, Start (rien attendu) ; un toucher bref sans glisser,")
main.note("puis le stylet tenu immobile.")
for key in ["A", "X", "Y", "R", "Select", "Start"]:
    main.press(key)
main.press("Touch@128@96", 60)
main.hold("Touch@128@96", 60)
main.note("3. L ; la tête touchée (tache 0) ; puis les 12 taches, chacune frottée jusqu'à être propre,")
main.note("de voisine en voisine à la croix (table des voisines relevée : lignes J de garage.log).")
main.press("L", 150, probe=True)
main.press("Touch@128@25", 120, probe=True)
route = clean_route(0)  # le second toucher de la tête vise la tache 0 (relevé)
for key, spot in route:
    if key:
        main.press(key, 70)
    body = spot in (0, 1, 2, 3, 5, 7, 9)
    main.rub(70, 186, 40, 160, rows=5 if body else 3, probe=False)
    main.probes.append(main.f - 2)
main.note("4. L : la vue d'ensemble ; les jambes touchées, frottées ; B.")
main.press("L", 150, probe=True)
main.press("Touch@128@160", 120, probe=True)
main.rub(70, 186, 40, 160, rows=8)
main.press("B", 150, probe=True)
main.note("5. La flèche du bas à gauche : la sortie (la saleté écrite dans la partie).")
main.press("Touch@16@176", 300, probe=True)
main.note("6. Polish Robo rouvert : la vue d'ensemble ; B (sortie ?), puis B quitte le Garage.")
main.press("A", 300, probe=True)
main.press("B", 300, probe=True)
main.press("B", 400, probe=True)
main.write(sys.argv[1] + "/garage_polish.keys")

cl = Film([
    "Phase 11, étape 11.3, Garage, G5 partie a (EXP-067) : le second film de Polish Robo, un",
    "chiffon Super déjà usé à 340 sur 350 et deux Dirty, donnés dans la mémoire de l'émulateur",
    "seulement (garage_film.lua avec HADRON_CLOTHS=1). Format de screens.lua ; explo-map.State.",
])
cl.open_polish()
cl.note("1. Le chiffon Super ; la tête ; frotter : le Super s'use (Dirty + 1), retour à Normal.")
cl.press("Touch@16@48", 90, probe=True)
cl.press("Touch@128@25", 120, probe=True)
cl.rub(70, 186, 40, 160, rows=4)
cl.note("Relâcher (la fin de l'usure), puis la vue d'ensemble revient d'elle-même.")
cl.press("", 150, probe=True)
cl.note("2. Le chiffon Dirty ; le bras gauche (le gun) ; frotter longtemps.")
cl.press("Touch@16@48", 90, probe=True)
cl.press("Touch@80@100", 120, probe=True)
cl.rub(70, 186, 40, 160, rows=16)
cl.note("3. B ; le chiffon Normal ; la poitrine ; frotter ; B ; la flèche : sortie.")
cl.press("B", 150, probe=True)
cl.press("Touch@16@16", 90, probe=True)
cl.press("Touch@128@70", 120, probe=True)
cl.rub(70, 186, 40, 160, rows=8)
cl.press("B", 150, probe=True)
cl.press("Touch@16@176", 300, probe=True)
cl.note("4. Polish Robo rouvert (les chiffons restants) ; le chiffon Dirty ; sortie ; B.")
cl.press("A", 300, probe=True)
cl.press("Touch@16@48", 90, probe=True)
cl.press("Touch@16@176", 300, probe=True)
cl.press("B", 400, probe=True)
cl.write(sys.argv[1] + "/garage_polish_cloths.keys")

li = Film([
    "Phase 11, étape 11.3, Garage, G5 partie a (EXP-067) : Polish ouvert depuis les listes de",
    "Customize (L, ou le bouton Polish touché : GarageCusPolishOpen, état 7, gros plan direct sur",
    "la tache de la pièce de la liste). Sauvegarde du développeur ; garage_film.lua ; explo-map.State.",
])
li.note("La carte (X), A sur Garage, A sur l'entrée 0 : la liste des corps.")
li.k(20, "X"); li.k(26)
li.k(200, "A"); li.k(204)
li.k(500, "A"); li.k(504)
li.probes += [698]
li.f = 700
li.note("1. L : le gros plan sur la tache 1 du corps porté ; frotter ; B ; B (retour à la liste).")
li.press("L", 300, probe=True)
li.rub(70, 186, 40, 160, rows=3)
li.press("B", 150, probe=True)
li.press("B", 300, probe=True)
li.note("2. B (le menu), le bas, A : la liste des guns ; deux fois le bas (un gun possédé, non porté :")
li.note("le bouton Polish n'agit que sur une pièce possédée) ; le bouton touché ; frotter ; B ; la flèche.")
li.press("B", 150, probe=True)
li.press("Down", 60)
li.press("A", 150, probe=True)
li.press("Down", 60)
li.press("Down", 120, probe=True)
li.press("Touch@40@178", 300, probe=True)
li.rub(70, 186, 40, 160, rows=3)
li.press("B", 150, probe=True)
li.press("Touch@16@176", 300, probe=True)
li.note("3. B, trois fois le bas, A : la liste des jambes ; L ; frotter ; B ; B ; B ; B (la carte).")
li.press("B", 150, probe=True)
for _ in range(3):
    li.press("Down", 60)
li.press("A", 150, probe=True)
li.press("L", 300, probe=True)
li.rub(70, 186, 40, 160, rows=3)
li.press("B", 150, probe=True)
li.press("B", 300, probe=True)
li.press("B", 150, probe=True)
li.press("B", 400, probe=True)
li.write(sys.argv[1] + "/garage_polish_list.keys")
