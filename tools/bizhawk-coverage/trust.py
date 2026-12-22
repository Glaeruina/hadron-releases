"""Après chaque compilation : BizHawk fait confiance à notre outil, sans fenêtre de confirmation.

Image : BizHawk garde une liste d'invités de confiance (config.ini, « TrustedExtTools ») avec
l'empreinte SHA-512 de chaque DLL. Une recompilation change la DLL, donc son empreinte : il
redemanderait. Ce script inscrit la nouvelle empreinte. Il ne touche qu'à la ligne de notre
outil (le reste du fichier est gardé octet pour octet) et vérifie que le résultat est encore
du JSON valide avant d'écrire. BizHawk doit être fermé (il réécrit config.ini en quittant) :
c'est déjà le cas pendant une compilation, sinon la DLL serait verrouillée.

Appelé par HadronCoverage.csproj (et HadronSound.csproj, avec le nom de sa DLL en argument)
après la copie de la DLL ; à la main :
    python -I tools/bizhawk-coverage/trust.py [HadronSound.dll]
"""

import hashlib
import json
import re
import sys

BIZHAWK = 'C:\\Emulators\\BizHawk'
CONFIG = BIZHAWK + '\\config.ini'
DLL = BIZHAWK + '\\ExternalTools\\' + (sys.argv[1] if len(sys.argv) > 1 else 'HadronCoverage.dll')

digest = 'SHA512:' + hashlib.sha512(open(DLL, 'rb').read()).hexdigest().upper()
with open(CONFIG, encoding='utf-8', newline='') as f:
    text = f.read()
config = json.loads(text)  # un config.ini illisible : on s'arrête sans écrire
if config.get('TrustedExtTools', {}).get(DLL) == digest:
    print('déjà de confiance')
else:
    key = json.dumps(DLL)  # le chemin tel que BizHawk l'écrit, barres obliques inverses doublées
    entry = f'{key}: "{digest}"'
    line = re.compile(re.escape(key) + r': "SHA512:[0-9A-F]+"')
    if line.search(text):
        text = line.sub(lambda _: entry, text)
    elif re.search(r'"TrustedExtTools": \{\}', text):
        text = text.replace('"TrustedExtTools": {}', '"TrustedExtTools": {\r\n    ' + entry + '\r\n  }', 1)
    else:
        text = text.replace('"TrustedExtTools": {', '"TrustedExtTools": {\r\n    ' + entry + ',', 1)
    assert json.loads(text)['TrustedExtTools'][DLL] == digest, 'config.ini mal modifié : rien écrit'
    with open(CONFIG, 'w', encoding='utf-8', newline='') as f:
        f.write(text)
    print('confiance mise à jour :', digest[:20], '…')
