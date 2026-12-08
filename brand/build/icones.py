"""Produit les icônes de l'application à partir de `brand/svg/`.

1. `brand/png/sauge-icone-1024.png` : source de `npm run tauri icon` (toutes les tailles).
2. Puis, avec `--finir`, remplace ce que `tauri icon` a tiré du grand dessin aux petites
   tailles : à 48 px et moins, la courbe disparaît, on prend la coupe petite taille (favicon).
   ⚠️ Sans cette étape, l'icône de la barre des tâches (16 et 32 px) n'a plus de courbe.

Ordre : `python brand/build/icones.py`, `npm run tauri icon brand/png/sauge-icone-1024.png`,
`python brand/build/icones.py --finir`. Rendu par Chrome ou Edge sans fenêtre.
"""

from __future__ import annotations

import argparse
import io
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

RACINE = Path(__file__).resolve().parents[2]
SVG = RACINE / "brand" / "svg"
PNG = RACINE / "brand" / "png"
ICONES = RACINE / "src-tauri" / "icons"
SEUIL_PETIT = 48


def navigateur() -> str:
    candidats = [
        shutil.which("chrome"), shutil.which("google-chrome"), shutil.which("chromium"),
        shutil.which("msedge"),
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ]
    for c in candidats:
        if c and Path(c).is_file():
            return c
    sys.exit("Ni Chrome ni Edge trouvé.")


def rendre(svg: Path, taille: int) -> Image.Image:
    """Rend un SVG carré à la taille exacte, fond transparent."""
    with tempfile.TemporaryDirectory() as d:
        page = Path(d) / "p.html"
        page.write_text(
            f'<!doctype html><html><body style="margin:0;background:transparent">'
            f'<img src="{svg.as_uri()}" width="{taille}" height="{taille}" style="display:block">'
            f"</body></html>", encoding="utf-8")
        sortie = Path(d) / "s.png"
        subprocess.run(
            [navigateur(), "--headless=new", "--disable-gpu", "--hide-scrollbars",
             "--default-background-color=00000000", f"--window-size={taille},{taille}",
             f"--screenshot={sortie}", page.as_uri()],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
        img = Image.open(io.BytesIO(sortie.read_bytes())).convert("RGBA")
    if img.size != (taille, taille):
        sys.exit(f"Rendu de {svg.name} : {img.size} au lieu de {taille}.")
    return img


def source():
    PNG.mkdir(parents=True, exist_ok=True)
    rendre(SVG / "sauge-icone.svg", 1024).save(PNG / "sauge-icone-1024.png")
    print("brand/png/sauge-icone-1024.png écrit.")


def finir():
    petites = {t: rendre(SVG / "sauge-favicon.svg", t) for t in (16, 24, 32, 48)}
    grandes = {t: rendre(SVG / "sauge-icone.svg", t) for t in (64, 256)}
    toutes = {**petites, **grandes}
    tailles = sorted(toutes)
    premiere = toutes[tailles[-1]]
    premiere.save(ICONES / "icon.ico", sizes=[(t, t) for t in tailles],
                  append_images=[toutes[t] for t in tailles[:-1]])
    petites[32].save(ICONES / "32x32.png")
    rendre(SVG / "sauge-favicon.svg", 44).save(ICONES / "Square44x44Logo.png")
    rendre(SVG / "sauge-favicon.svg", 30).save(ICONES / "Square30x30Logo.png")
    # Contrôle : chaque taille de l'ICO doit venir de la bonne source.
    ico = Image.open(ICONES / "icon.ico")
    lues = sorted(s[0] for s in ico.info["sizes"])
    if lues != tailles:
        sys.exit(f"icon.ico contient {lues}, attendu {tailles}.")
    for t in tailles:
        ico.size = (t, t)
        ico.load()
        attendu = toutes[t]
        if ico.convert("RGBA").tobytes() != attendu.tobytes():
            sys.exit(f"icon.ico, {t} px : ce n'est pas l'image attendue.")
    print(f"icon.ico ({tailles}), 32x32.png, Square30 et Square44 : coupe petite taille "
          f"jusqu'à {SEUIL_PETIT} px.")


if __name__ == "__main__":
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("--finir", action="store_true")
    if a.parse_args().finir:
        finir()
    else:
        source()
