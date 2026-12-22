"""Indices sur chaque fonction, tirés du pseudo-C (outil Hadron) : une table des matières.

Image : une fonction sans nom est une porte anonyme ; par la fenêtre, on voit ce qu'elle cite
(« stg.nsbmd », « jnt_kataR »), qui elle appelle, qui l'appelle, si elle aiguille sur un état.
Ce ne sont que des indices, jamais des noms : ils disent où chercher, pas ce que fait la
fonction (discipline de connaissance, les consignes du projet). Les noms restent dans names.csv.

Une ligne par fonction dans <sortie> (par défaut extracted/decomp/index.txt) :
    ov002 020f5050 UpdateRobo | scènes … | textes … | appelle … | appelée par … | switch … | indirects n | structures …
(les scènes viennent de la carte de couverture, tools/disasm/coverage.csv, si elle existe).
Le pseudo-C (extracted/decomp, DecompileAll.java) ne montre les textes en clair que s'il les
reconnaît ; ailleurs il écrit &data_020b7c5c : ce script lit alors les octets à cette adresse
dans les fichiers extraits par dsd (extracted/dsd/rom) et garde une suite de caractères
imprimables terminée par un zéro. annotate.py recopie ensuite ces indices (« ;; ~ ») en tête
des fonctions sans nom du désassemblage annoté.

Usage (depuis la racine du dépôt, après DecompileAll.java, avant annotate.py) :
    python -I tools/disasm/hints.py extracted/decomp extracted/dsd/rom
Tout ce qui est produit contient des textes du jeu : extracted/, ignoré par git.
"""

import collections
import glob
import os
import re
import sys

HEADER = re.compile(r'^// (\w+) ([0-9a-f]{8}) (\S+) :')
DATA = re.compile(r'\bdata_(?:(ov\d{3})_)?([0-9a-f]{8})\b')
LITERAL = re.compile(r'"((?:[^"\\]|\\.){3,})"')
CALL = re.compile(r'\b([A-Za-z_]\w*)\s*\(')
CASE = re.compile(r'^\s*case\s', re.M)
SWITCH = re.compile(r'\bswitch\s*\(')
INDIRECT = re.compile(r'\(\*\*?\(code \*')
PRINTABLE = set(range(0x20, 0x7F))
ATLAS = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'structs.csv')


def load_images(rom):
    """Les mémoires que dsd a extraites : {module: (adresse de chargement, octets)}."""
    def base_of(yaml_path, key='base_address'):
        for line in open(yaml_path, encoding='utf-8'):
            if line.strip().startswith(key + ':'):
                return int(line.split(':', 1)[1])
        raise ValueError(f'{key} absent de {yaml_path}')

    images = {}
    for module, name in (('main', 'arm9'), ('itcm', 'itcm'), ('dtcm', 'dtcm')):
        path = os.path.join(rom, 'arm9', name + '.bin')
        if os.path.exists(path):
            images[module] = (base_of(os.path.join(rom, 'arm9', name + '.yaml')), open(path, 'rb').read())
    overlays = os.path.join(rom, 'arm9_overlays')
    base = None
    for line in open(os.path.join(overlays, 'overlays.yaml'), encoding='utf-8'):
        line = line.strip()
        if line.startswith('base_address:'):
            base = int(line.split(':', 1)[1])
        elif line.startswith('file_name:'):
            name = line.split(':', 1)[1].strip()
            images[name[:-4]] = (base, open(os.path.join(overlays, name), 'rb').read())
    return images


def read_text(images, module, address):
    """Le texte rangé à cette adresse, ou None : imprimable, au moins 3 caractères, une lettre."""
    image = images.get(module)
    if image is None:
        return None
    base, data = image
    start = address - base
    if not 0 <= start < len(data):
        return None
    end = data.find(b'\0', start, start + 80)
    if end - start < 3 or any(b not in PRINTABLE for b in data[start:end]):
        return None
    text = data[start:end].decode('ascii')
    return text if any(c.isalpha() for c in text) else None


def data_module(module, overlay, address):
    """Le module d'une donnée data_… : l'overlay nommé, sinon d'après l'adresse."""
    if overlay:
        return overlay
    if 0x01FF8000 <= address < 0x02000000:
        return 'itcm'
    if 0x027E0000 <= address < 0x027E4000:
        return 'dtcm'
    return 'main'


def main(decomp, rom, out):
    images = load_images(rom)
    atlas = sorted({l.split(';', 1)[0] for l in open(ATLAS, encoding='utf-8') if not l.startswith('#')} - {''})
    atlas_use = re.compile(r'\b(' + '|'.join(atlas) + r')\b')

    functions = {}  # nom → (module, adresse, texte)
    for path in glob.glob(os.path.join(decomp, '*', '*.c')):
        text = open(path, encoding='utf-8').read()
        m = HEADER.match(text)
        if m:
            functions[m.group(3)] = (m.group(1), m.group(2), text)

    calls = {}
    callers = collections.defaultdict(set)
    for name, (_, _, text) in functions.items():
        body = text.split('{', 1)[-1]  # après la signature
        called = [c for c in dict.fromkeys(CALL.findall(body)) if c in functions and c != name]
        calls[name] = called
        for c in called:
            callers[c].add(name)

    named = lambda n: not n.startswith(('func_', 'FUN_'))
    # Les scènes où la fonction s'exécute (carte de couverture, coverage.py), s'il y en a.
    scenes = {}
    coverage = os.path.join(os.path.dirname(ATLAS), 'coverage.csv')
    if os.path.exists(coverage):
        for line in open(coverage, encoding='utf-8'):
            if not line.startswith('#') and line.strip():
                m, a, s = line.rstrip('\n').split(';')
                scenes[(m, a)] = s
    lines = []
    for name, (module, address, text) in functions.items():
        texts = list(dict.fromkeys(LITERAL.findall(text)))
        for overlay, addr in DATA.findall(text):
            t = read_text(images, data_module(module, overlay, int(addr, 16)), int(addr, 16))
            if t and t not in texts:
                texts.append(t)
        parts = [f'{module} {address} {name}']
        if (module, address) in scenes:
            parts.append('scènes ' + scenes[(module, address)])
        if texts:
            parts.append('textes ' + ', '.join(f'"{t}"' for t in texts[:12]) + (f' (+{len(texts) - 12})' if len(texts) > 12 else ''))
        ours = [c for c in calls[name] if named(c)]
        if calls[name]:
            parts.append(f'appelle {len(calls[name])}' + (' : ' + ', '.join(ours[:10]) if ours else ''))
        mine = sorted(c for c in callers[name] if named(c))
        if callers[name]:
            parts.append(f'appelée par {len(callers[name])}' + (' : ' + ', '.join(mine[:6]) if mine else ''))
        switches = len(SWITCH.findall(text))
        if switches:
            parts.append(f'switch {switches} ({len(CASE.findall(text))} cas)')
        indirect = len(INDIRECT.findall(text))
        if indirect:
            parts.append(f'indirects {indirect}')
        used = sorted(set(atlas_use.findall(text.split('\n', 1)[1])))
        if used:
            parts.append('structures ' + ', '.join(used))
        lines.append((module, address, ' | '.join(parts)))
    lines.sort()
    with open(out, 'w', encoding='utf-8', newline='\n') as f:
        for _, _, line in lines:
            f.write(line + '\n')
    return {(m, int(a, 16)): line for m, a, line in lines}


if __name__ == '__main__':
    decomp = sys.argv[1] if len(sys.argv) > 1 else 'extracted/decomp'
    rom = sys.argv[2] if len(sys.argv) > 2 else 'extracted/dsd/rom'
    out = sys.argv[3] if len(sys.argv) > 3 else os.path.join(decomp, 'index.txt')
    index = main(decomp, rom, out)
    # Contrôle : deux faits connus (FindRoboBones cite ses os en clair ; LoadArenaDecor lit le
    # nom de ses fichiers d'animation par une donnée) doivent ressortir.
    assert '"jnt_kataR"' in index[('ov002', 0x020FAA84)], 'textes en clair perdus'
    assert '.nsbca' in index[('main', 0x0202694C)], 'textes lus dans la ROM perdus'
    print(f'{len(index)} fonctions → {out}')
