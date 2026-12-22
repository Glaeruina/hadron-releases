"""Ajoute l'adresse de chaque instruction aux listings de `dsd dis`, et nos noms (outil Hadron).

Image : `dsd dis` désassemble tout le jeu en fichiers texte, mais ne donne l'adresse qu'au début
de chaque fonction et aux étiquettes. Ce script recompte, ligne par ligne, la place de chaque
instruction ou donnée, et l'écrit en tête de ligne : une recherche `grep 020f94c8` tombe alors
juste sur l'instruction, même au milieu d'une fonction.

Règles de comptage : une étiquette `func_…: ; 0xADRESSE` ou `.L_ADRESSE:` remet le compteur à
son adresse ; une instruction compte 4 octets dans une fonction ARM, 2 dans une fonction Thumb
(`thumb_func_start`) ; `.word` 4 octets par valeur, `.short` 2, `.byte` 1. Chaque étiquette
recale le compteur : une erreur ne survit pas à la suivante.

Les noms : la table `tools/disasm/names.csv` (la nôtre, versionnée : module, adresse, nom, rôle,
source) est recopiée en commentaires, tous marqués `;;` :
- en tête d'une fonction ou d'une donnée nommée : `;; == [Nom] rôle` ;
- sur une instruction nommée (un point au milieu d'une fonction) : `;; @ [Nom] rôle` ;
- sur toute ligne qui appelle ou cite une adresse nommée : `;; → [Nom]`.
Une recherche `grep "\\[EndSceneStep\\]"` trouve alors la fonction et tous ses appelants.

Usage (depuis la racine du dépôt) :
    python -I tools/disasm/annotate.py extracted/disasm extracted/disasm/annotated
    python -I tools/disasm/annotate.py --names-only extracted/disasm/arm7
La seconde forme réécrit sur place les listings ARM7 de Ghidra (déjà adressés) : elle retire nos
anciens commentaires `;;` et pose ceux de la table actuelle. Les fichiers produits contiennent du
code du jeu : ils restent dans `extracted/`, ignoré par git.
"""

import os
import re
import sys

FUNC = re.compile(r'^(\w+):\s*;\s*0x([0-9a-fA-F]+)')
LOCAL = re.compile(r'^\.L_([0-9a-fA-F]{8}):')
SIZES = {'.word': 4, '.short': 2, '.hword': 2, '.byte': 1}
# Un symbole de dsd : func_0203c820, func_ov002_020e5cac, data_020c8410, data_ov002_02109c80.
SYMBOL = re.compile(r'\b(?:func|data)_(?:(ov\d{3})_)?([0-9a-fA-F]{8})\b')
# Une adresse écrite en clair (listings ARM7 de Ghidra : `bl 0x03806040`, `; = 0x0380abd4`).
PLAIN = re.compile(r'0x([0-9a-fA-F]{8})\b')
# Le module d'un fichier de dsd : `_dsd_gap@main_3.s` → main, `…@ov002_3.s` → ov002.
FILE_MODULE = re.compile(r'@(main|itcm|dtcm|ov\d{3})_\d+\.s$')
MARK = ' ;; '
NAMES = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'names.csv')
# Les indices de hints.py (textes cités, appels…), s'ils ont été produits.
HINTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'extracted', 'decomp', 'index.txt')


def load_hints(path=HINTS):
    """Les indices : {(module, adresse): texte après le nom} ; vide si le fichier manque."""
    hints = {}
    if os.path.exists(path):
        for line in open(path, encoding='utf-8'):
            head, _, rest = line.rstrip('\n').partition(' | ')
            if rest:
                module, address, _ = head.split(' ', 2)
                hints[(module, int(address, 16))] = rest
    return hints


def load_names(path=NAMES):
    """La table des noms : {(module, adresse): (nom, rôle)} ; vide si le fichier manque."""
    names = {}
    if not os.path.exists(path):
        return names
    with open(path, encoding='utf-8') as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith('#'):
                continue
            parts = line.split(';')
            if len(parts) < 4:
                continue
            module, address, name = (p.strip() for p in parts[:3])
            # Le rôle peut contenir des « ; » : la source est toujours le dernier champ.
            role = ';'.join(parts[3:-1] if len(parts) > 4 else parts[3:]).strip()
            names[(module, int(address, 16))] = (name, role)
    return names


def symbol_module(overlay, address):
    """Le module d'un symbole de dsd sans préfixe d'overlay : selon la plage d'adresses."""
    if overlay:
        return overlay
    if 0x01FF8000 <= address < 0x02000000:
        return 'itcm'
    if 0x027E0000 <= address < 0x02800000:
        return 'dtcm'
    return 'main'


def references(text, module, names, own=None):
    """Les noms cités par une ligne (sans le symbole qu'elle définit), dans l'ordre, sans
    doublon."""
    found = []
    if module == 'arm7':
        keys = [('arm7', int(a, 16)) for a in PLAIN.findall(text)]
    else:
        keys = [(symbol_module(ov, int(a, 16)), int(a, 16)) for ov, a in SYMBOL.findall(text)]
    for key in keys:
        if key == own or key not in names:
            continue
        name = names[key][0]
        if name not in found:
            found.append(name)
    return found


# Les directives qui répètent le nom de la fonction : rien à y ajouter.
DIRECTIVES = ('.global', 'arm_func_start', 'arm_func_end', 'thumb_func_start', 'thumb_func_end')


def with_names(text, module, names, address=None, header=None):
    """La ligne `text` avec nos commentaires : en-tête nommé (`header` = clé de la fonction ou
    de la donnée définie), instruction nommée (`address`), noms cités."""
    if text.strip().startswith(DIRECTIVES):
        return text
    notes = []
    if header is not None and header in names:
        name, role = names[header]
        notes.append(f'== [{name}] {role}')
    elif address is not None and (module, address) in names:
        name, role = names[(module, address)]
        notes.append(f'@ [{name}] {role}')
    refs = references(text, module, names, own=header or (module, address))
    if refs:
        notes.append('→ ' + ', '.join(f'[{n}]' for n in refs))
    return text + (MARK + ' ; '.join(notes) if notes else '')


def annotate(lines, module='main', names=None, hints=None):
    names = names or {}
    hints = hints or {}
    pc = None
    thumb = False
    named_start = None  # l'adresse de la fonction ou donnée dont l'en-tête vient d'être nommé
    for line in lines:
        text = line.rstrip('\n')
        stripped = text.strip()
        m = FUNC.match(stripped) or LOCAL.match(stripped)
        if m:
            pc = int(m.groups()[-1], 16)
            header = None
            if FUNC.match(stripped):
                sym = SYMBOL.match(stripped)
                if sym:
                    header = (symbol_module(sym.group(1), pc), pc)
            named_start = pc if header in names else None
            line = with_names(f'{"":8}  {text}', module, names, header=header)
            # Une fonction sans nom : ses indices, jamais un nom (hints.py).
            if header not in names and header in hints:
                line += MARK + '~ ' + hints[header]
            yield line
            continue
        if stripped.startswith('arm_func_start'):
            thumb = False
        elif stripped.startswith('thumb_func_start'):
            thumb = True
        word = stripped.split(maxsplit=1)[0] if stripped else ''
        size = 0
        if word in SIZES:
            values = stripped.split(maxsplit=1)[1].split(',') if ' ' in stripped else []
            size = SIZES[word] * max(1, len(values))
        elif stripped and not stripped.startswith(('.', ';', '@')) and not stripped.endswith(':') \
                and not word.endswith('_func_start') and not word.endswith('_func_end'):
            size = 2 if thumb else 4
        if size and pc is not None:
            # La première ligne d'une fonction ou d'une donnée nommée en tête : pas de second
            # « @ ».
            at = None if pc == named_start else pc
            named_start = None
            yield with_names(f'{pc:08x}  {text}', module, names, address=at)
            pc += size
        else:
            # Une étiquette de donnée (`data_…:`) sans adresse : nommée par son symbole.
            sym = SYMBOL.match(stripped)
            header = None
            if sym and stripped.endswith(':'):
                a = int(sym.group(2), 16)
                header = (symbol_module(sym.group(1), a), a)
                named_start = a if header in names else None
            yield with_names(f'{"":8}  {text}', module, names, header=header)


ARM7_HEADER = re.compile(r'^; ==== func_([0-9a-fA-F]{8})')
ARM7_LINE = re.compile(r'^([0-9a-fA-F]{8})\s')


def name_arm7(lines, names):
    """Un listing ARM7 de Ghidra (déjà adressé) : anciens `;;` retirés, noms actuels posés."""
    named_start = None
    for line in lines:
        text = line.rstrip('\n').split(MARK, 1)[0]
        h = ARM7_HEADER.match(text)
        if h:
            key = ('arm7', int(h.group(1), 16))
            named_start = key[1] if key in names else None
            yield with_names(text, 'arm7', names, header=key)
            continue
        a = ARM7_LINE.match(text)
        address = int(a.group(1), 16) if a else None
        if address is not None and address == named_start:
            address = None
        if address is not None:
            named_start = None
        yield with_names(text, 'arm7', names, address=address)


def main(args):
    names = load_names()
    if args[0] == '--names-only':
        folder = args[1]
        for name in sorted(os.listdir(folder)):
            if not name.endswith('.s'):
                continue
            path = os.path.join(folder, name)
            with open(path, encoding='utf-8', errors='replace') as f:
                out = '\n'.join(name_arm7(f, names)) + '\n'
            with open(path, 'w', encoding='utf-8', newline='\n') as f:
                f.write(out)
            print(name, 'nommé')
        return
    src, dst = args
    os.makedirs(dst, exist_ok=True)
    hints = load_hints()
    print(len(names), 'noms lus dans', NAMES, ';', len(hints), 'indices')
    for name in sorted(os.listdir(src)):
        if not name.endswith('.s'):
            continue
        m = FILE_MODULE.search(name)
        module = m.group(1) if m else 'main'
        with open(os.path.join(src, name), encoding='utf-8', errors='replace') as f:
            out = '\n'.join(annotate(f, module, names, hints)) + '\n'
        with open(os.path.join(dst, name), 'w', encoding='utf-8', newline='\n') as f:
            f.write(out)
        print(name, 'annoté')


if __name__ == '__main__':
    main(sys.argv[1:])
