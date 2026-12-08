"""Mesure les couples encre/fond de src/styles.css (WCAG 2.2 AA).

Une couleur n'est pas conforme, un COUPLE l'est : chaque encre est mesuree contre le fond sur
lequel elle s'affiche reellement. 4,5:1 pour le texte, 3:1 pour un bord de composant.
Sort en 1 si un couple echoue. Usage : python scripts/verifier-contrastes.py
"""

import importlib.util
import re
import sys
from pathlib import Path

CSS = Path(__file__).resolve().parent.parent / "src" / "styles.css"

# (encre, fond, seuil, ou)
COUPLES = [
    ("encre", "fond", 4.5, "texte courant"),
    ("encre-douce", "fond", 4.5, "sous-titre, message, pied"),
    ("sauge", "fond", 4.5, "titre et liens"),
    ("encre", "sauge-claire", 4.5, "avertissement, bulle de l'utilisateur"),
    ("sauge", "sauge-claire", 4.5, "lien dans l'avertissement"),
    ("#ffffff", "sauge", 4.5, "bouton principal"),
    ("sauge", "surface", 4.5, "bouton secondaire"),
    ("encre", "surface", 4.5, "bulle de Sauge, champ de saisie"),
    ("alerte", "alerte-fond", 4.5, "bulle d'urgence"),
    ("bord", "surface", 3.0, "bord du champ de saisie"),
    ("bord", "fond", 3.0, "bord sur le fond"),
    ("encre", "fond", 4.5, "lien de navigation"),
    ("encre", "sauge-claire", 4.5, "lien de navigation actif ou survole"),
    ("encre-douce", "surface", 4.5, "meta, aide et lecture dans une carte"),
    ("encre-douce", "sauge-claire", 4.5, "titre de navigation sur fond survole"),
    ("sauge", "surface", 4.5, "lien-bouton dans une carte"),
    ("alerte", "surface", 4.5, "bouton Supprimer"),
    ("alerte", "fond", 3.0, "bord du bouton Supprimer"),
    ("vigilance", "vigilance-fond", 4.5, "avertissement doux, rappel en retard"),
    ("#ffffff", "sauge", 4.5, "onglet actif"),
    ("encre", "surface", 4.5, "onglet inactif"),
    ("encre", "bande", 4.5, "etiquette de point sur la bande de reference"),
    ("sauge", "bande", 3.0, "trait de courbe sur la bande"),
    ("sauge", "surface", 3.0, "trait de courbe hors bande"),
]


# Couleurs du logo, lues dans le generateur de brand/ (meme source que les SVG).
LOGO = [
    ("SAUGE", "FOND", 3.0, "symbole sur le fond de l'application"),
    ("SAUGE", "#ffffff", 3.0, "symbole sur blanc"),
    ("ENCRE", "FOND", 4.5, "nom dans le logo"),
    ("SAUGE_CLAIRE", "ENCRE", 3.0, "symbole inverse sur fond sombre"),
    ("ENCRE_INVERSE", "ENCRE", 4.5, "nom inverse sur fond sombre"),
    ("FOND", "SAUGE", 3.0, "feuille sur la tuile de l'icone"),
]


def logo() -> dict:
    chemin = CSS.parents[1] / "brand" / "build" / "generer.py"
    spec = importlib.util.spec_from_file_location("generer", chemin)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return {k: getattr(m, k) for k in ("SAUGE", "SAUGE_CLAIRE", "FOND", "ENCRE", "ENCRE_INVERSE")}


def variables() -> dict:
    texte = CSS.read_text(encoding="utf-8")
    return {n: v for n, v in re.findall(r"--([a-z-]+):\s*(#[0-9a-fA-F]{6})", texte)}


def luminance(hexa: str) -> float:
    canaux = [int(hexa[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    lin = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in canaux]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def rapport(a: str, b: str) -> float:
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def main() -> int:
    v = variables()
    echec = 0
    for encre, fond, seuil, ou in COUPLES:
        ce = encre if encre.startswith("#") else v[encre]
        cf = fond if fond.startswith("#") else v[fond]
        r = rapport(ce, cf)
        ok = r >= seuil
        echec |= not ok
        print(f"{'OK ' if ok else 'NON'} {r:5.2f}:1 (seuil {seuil}) {encre} sur {fond} : {ou}")
    l = logo()
    for encre, fond, seuil, ou in LOGO:
        ce = encre if encre.startswith("#") else l[encre]
        cf = fond if fond.startswith("#") else l[fond]
        r = rapport(ce, cf)
        ok = r >= seuil
        echec |= not ok
        print(f"{'OK ' if ok else 'NON'} {r:5.2f}:1 (seuil {seuil}) logo {encre} sur {fond} : {ou}")
    # Le logo et l'interface partagent leurs couleurs : une derive entre les deux se voit ici.
    for css, cle in (("sauge", "SAUGE"), ("fond", "FOND"), ("encre", "ENCRE")):
        if v[css].lower() != l[cle].lower():
            echec = 1
            print(f"NON derive : --{css} {v[css]} dans styles.css, {cle} {l[cle]} dans le logo")
    return 1 if echec else 0


if __name__ == "__main__":
    sys.exit(main())
