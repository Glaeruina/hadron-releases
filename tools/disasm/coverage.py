"""La carte de couverture : quelles fonctions s'exécutent dans chaque scène (outil Hadron).

Image : le relevé de l'outil HadronCoverage (tools/bizhawk-coverage) est une liste
d'adresses surlignées ; ce script range chaque adresse dans sa fonction, et note la scène
dans la table versionnée tools/disasm/coverage.csv (module;adresse;scènes) : nos mesures,
des adresses et des noms de scènes, jamais du code du jeu.

Les overlays partagent leurs adresses : l'outil note quelques octets de chaque place
d'overlay (lignes F) après chaque chargement ; on les compare aux fichiers extraits par dsd
pour savoir quel overlay occupait la place quand une adresse a été exécutée. Une adresse est
rangée dans la fonction dont le début (désassemblage de dsd) la précède, dans le même module.

Usage (depuis la racine du dépôt) :
    python -I tools/disasm/coverage.py <scène> traces/coverage/<scène>.log
La scène est d'abord retirée de la table, puis remise d'après le relevé : relançable.
"""

import bisect
import collections
import glob
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, '..', '..')
TABLE = os.path.join(HERE, 'coverage.csv')
DISASM = os.path.join(ROOT, 'extracted', 'disasm')
ROM = os.path.join(ROOT, 'extracted', 'dsd', 'rom')
FUNC = re.compile(r'^\s*(?:arm|thumb)_func_start\s+func_(?:ov\d{3}_)?([0-9a-f]{8})', re.M)
SLOT_A, SLOT_B = 0x020E2740, 0x02118020  # les deux places d'overlay (docs/re/memory-map.md)


def function_starts():
    """{module: adresses de début de fonction, triées} d'après le désassemblage de dsd."""
    starts = {}
    for path in glob.glob(os.path.join(DISASM, '_dsd_gap@*.s')):
        module = re.search(r'@(\w+?)_\d+\.s$', path).group(1)
        text = open(path, encoding='utf-8', errors='replace').read()
        found = sorted({int(a, 16) for a in FUNC.findall(text)})
        if found:
            starts[module] = found
    return starts


def overlays():
    """{module: (base, taille du code, 32 octets d'empreinte à base + 16)}."""
    out, base, size = {}, None, None
    folder = os.path.join(ROM, 'arm9_overlays')
    for line in open(os.path.join(folder, 'overlays.yaml'), encoding='utf-8'):
        line = line.strip()
        if line.startswith('base_address:'):
            base = int(line.split(':', 1)[1])
        elif line.startswith('code_size:'):
            size = int(line.split(':', 1)[1])
        elif line.startswith('file_name:'):
            name = line.split(':', 1)[1].strip()
            data = open(os.path.join(folder, name), 'rb').read()
            out[name[:-4]] = (base, size, data[16:48].hex())
    return out


def module_of(address, loaded, ovl):
    """Le module qui contient l'adresse, d'après les overlays en place ; None si aucun."""
    if 0x01FF8000 <= address < 0x02000000:
        return 'itcm'
    if 0x02000000 <= address < SLOT_A:
        return 'main'
    for module in loaded:
        base, size, _ = ovl[module]
        if base <= address < base + size:
            return module
    return None


def read_log(path, ovl):
    """Les adresses exécutées, par module : {module: set(adresses)}, et les inconnues."""
    by_print = {fp: m for m, (_, _, fp) in ovl.items()}
    hits = collections.defaultdict(set)
    unknown = 0
    loaded = []
    first_load = True
    for line in open(path, encoding='utf-8'):
        parts = line.rstrip('\n').split(';')
        if parts[0] == 'S' and first_load:
            # La 1re sauvegarde chargée en cours de séance : ce qui précède est le démarrage du
            # jeu, écarté ; ensuite, tout s'additionne (une séance de jeu peut en charger d'autres).
            hits.clear()
            unknown = 0
            first_load = False
        elif parts[0] == 'F':
            loaded = [by_print[fp] for fp in parts[2:4] if fp in by_print]
        elif parts[0] == 'H':
            address = int(parts[2], 16)
            module = module_of(address, loaded, ovl)
            if module:
                hits[module].add(address)
            else:
                unknown += 1
    return hits, unknown


def main(scene, log):
    starts = function_starts()
    ovl = overlays()
    hits, unknown = read_log(log, ovl)
    executed = set()
    for module, addresses in hits.items():
        table = starts.get(module, [])
        for address in addresses:
            i = bisect.bisect_right(table, address) - 1
            if i >= 0:
                executed.add((module, table[i]))
    # La table : la scène retirée partout, puis remise sur les fonctions exécutées.
    rows = collections.defaultdict(set)
    if os.path.exists(TABLE):
        for line in open(TABLE, encoding='utf-8'):
            if line.startswith('#') or not line.strip():
                continue
            module, address, scenes = line.rstrip('\n').split(';')
            rows[(module, int(address, 16))] = set(scenes.split()) - {scene}
    for key in executed:
        rows[key].add(scene)
    with open(TABLE, 'w', encoding='utf-8', newline='\n') as f:
        f.write('# module;adresse;scènes (tools/disasm/coverage.py)\n')
        for (module, address), scenes in sorted(rows.items()):
            if scenes:
                f.write(f'{module};{address:08x};{" ".join(sorted(scenes))}\n')
    # Le bilan, par module : fonctions exécutées dans la scène, sur le total.
    count = collections.Counter(m for m, _ in executed)
    print(f'{scene} : {len(executed)} fonctions exécutées ; {unknown} adresses hors des modules connus')
    for module in sorted(count):
        print(f'  {module:6} {count[module]:5} / {len(starts.get(module, []))}')
    # Contrôle : la lecture générale de la manette (0x0203EA48) passe à chaque image
    # (tools/bizhawk-lua/README.md) : sa fonction est dans toute scène.
    pad = starts['main'][bisect.bisect_right(starts['main'], 0x0203EA48) - 1]
    assert ('main', pad) in executed, 'la lecture de la manette manque : relevé incomplet ?'
    return executed


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2])
