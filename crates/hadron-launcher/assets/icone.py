"""L'icône de Hadron : la tête du Robo Hadron de face, en pixels (notre dessin, `icone.html`).

python -I icone.py   → icone.png (256 px) et icone.ico (256, 64, 48, 32, 24, 16 px), à côté de ce fichier.

La page fait le dessin (formes vectorielles, pixellisation, palette) ; ce script l'ouvre dans Edge sans
fenêtre, lit les images qu'elle écrit, puis assemble le fichier d'icône de Windows (des PNG rangés
dans un ICO).
"""
import base64
import pathlib
import struct
import subprocess
import sys
import tempfile

EDGE = pathlib.Path("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe")
SIZES = (256, 64, 48, 32, 24, 16)

here = pathlib.Path(__file__).resolve().parent
with tempfile.TemporaryDirectory() as profile:
    dom = subprocess.run(
        [str(EDGE), "--headless", "--disable-gpu", f"--user-data-dir={profile}", "--no-first-run",
         "--virtual-time-budget=5000", "--allow-file-access-from-files", "--dump-dom",
         (here / "icone.html").as_uri()],
        capture_output=True, text=True, timeout=60, check=True,
    ).stdout
prefix = "data:image/png;base64,"
images = {}
for line in dom.split('<pre id="out">', 1)[-1].split("</pre>", 1)[0].splitlines():
    size, _, url = line.partition(" ")
    if url.startswith(prefix):
        images[int(size)] = base64.b64decode(url[len(prefix):])
if set(images) != set(SIZES):
    sys.exit(f"la page n'a pas donné toutes les tailles : {sorted(images)}")
for size, data in images.items():
    if data[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack(">II", data[16:24]) != (size, size):
        sys.exit(f"image de {size} px illisible")

(here / "icone.png").write_bytes(images[256])
ico, at = struct.pack("<HHH", 0, 1, len(SIZES)), 6 + 16 * len(SIZES)
for size in SIZES:
    data = images[size]
    ico += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
    at += len(data)
(here / "icone.ico").write_bytes(ico + b"".join(images[size] for size in SIZES))
print(f"icone.png et icone.ico : {', '.join(f'{s} px' for s in SIZES)}")
