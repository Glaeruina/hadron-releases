"""Assemble les images du README (`docs/images/`) à partir de `out/showcase/`.

    cargo test -p hadron-client --test gpu -- --ignored showcase::   # HADRON_SHOWCASE=390,690,2
    uv run --no-project --with pillow python tools/showcase/assemble.py [widescreen] [map] [garage]

Le combat : la même démo, le même tour ; les deux écrans de la DS, puis celui du haut qui grandit et
s'ouvre au 16:9.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SRC, OUT = Path("out/showcase"), Path("docs/images")
SIZE = (912, 512)


def smooth(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def film(name, frames, ms, quality):
    path = OUT / name
    frames[0].save(path, save_all=True, append_images=frames[1:], duration=ms, loop=0, quality=quality, method=6)
    print(path, len(frames), "images,", path.stat().st_size // 1000, "Ko")


FONT = "crates/hadron-launcher/assets/Barlow-SemiBold.ttf"
BACK = "#0d1b24"
BAND = 36


def screens(both):
    """La photo des deux écrans de la DS, coupée : le haut, le bas."""
    half = both.height // 2
    return both.crop((0, 0, both.width, half)), both.crop((0, half, both.width, both.height))


def titled(image, text):
    """L'image sous un bandeau qui la nomme : rien n'est caché."""
    out = Image.new("RGB", (image.width, image.height + BAND), "#08131a")
    out.paste(image, (0, BAND))
    draw, font = ImageDraw.Draw(out), ImageFont.truetype(FONT, 22)
    draw.text((image.width / 2, BAND / 2), text, font=font, fill="#ffa94d", anchor="mm")
    return out


def compare(name, ds, wide):
    """De la DS (photos `ds`*) au 16:9 (photos `wide`*), prises aux mêmes tours."""
    w, h = SIZE
    tours = sorted(p.stem[len(ds):] for p in SRC.glob(f"{ds}*.png"))
    frames = []
    for k, tour in enumerate(tours):
        t = k / len(tours)
        # Les deux écrans ; celui du haut grandit pendant que l'autre descend ; le rideau du 16:9 ;
        # au bout, un fondu vers le début.
        grown, opened = smooth((t - 0.27) / 0.09), smooth((t - 0.40) / 0.12)
        frame = Image.new("RGB", SIZE, BACK)
        if opened < 1:
            top, bottom = screens(Image.open(SRC / f"{ds}{tour}.png").convert("RGB"))
            high = round(h / 2 * (1 + grown))
            size = (round(high * 4 / 3), high)
            left = (w - size[0]) // 2
            frame.paste(top.resize(size, Image.LANCZOS), (left, 0))
            if grown < 1:
                frame.paste(bottom.resize((round(h / 2 * 4 / 3), h // 2), Image.LANCZOS), ((w - round(h / 2 * 4 / 3)) // 2, high))
        if opened > 0:
            large = Image.open(SRC / f"{wide}{tour}.png").convert("RGB")
            large = large.resize(SIZE, Image.LANCZOS)
            x = round(w * opened)
            frame.paste(large.crop((0, 0, x, h)), (0, 0))
            if x < w:
                ImageDraw.Draw(frame).rectangle((x - 2, 0, x + 1, h), fill="white")
        frames.append(titled(frame, "Hadron, 16:9" if opened > 0.5 else "Nintendo DS"))
    last = 8
    for k in range(last):
        frames[-last + k] = Image.blend(frames[-last + k], frames[0], (k + 1) / (last + 1))
    film(f"{name}.webp", frames, 67, 60)


def settings():
    pictures = [Image.open(p).convert("RGB") for p in sorted(SRC.glob("menu_*.png"))]
    film("settings.webp", pictures, 1800, 90)


def stills():
    """Le launcher : son test le photographie (`cargo test -p hadron-launcher -- --ignored photos`)."""
    path = OUT / "launcher.webp"
    Image.open("out/launcher/en_2_pret.png").convert("RGB").save(path, quality=88, method=6)
    print(path, path.stat().st_size // 1000, "Ko")


OUT.mkdir(parents=True, exist_ok=True)
# Compresser prend une minute par film : ceux dont on donne le nom, ou tous.
for job in (("widescreen", "ds_", "wide_"), ("map", "map_ds_", "map_wide_"), ("garage", "garage_ds_", "garage_wide_")):
    if len(sys.argv) < 2 or job[0] in sys.argv[1:]:
        compare(*job)
settings()
stills()
