"""Produit tous les fichiers du logo de Sauge à partir d'une seule géométrie.

⛔ Ne pas retoucher les SVG de `brand/svg/` à la main : corriger ici, puis relancer
`python brand/build/generer.py`. Le contrôle `--verifier` échoue si un fichier diffère de ce
que produit ce script.

Forme validée par painteau le 2026-12-08 (forme C v3) : une feuille légèrement courbée, tournée
de 45 degrés, dont la nervure est une courbe de suivi (montée, marche, montée). La courbe est
posée sur la nervure : chaque point est décalé du milieu des deux bords à sa hauteur.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

RACINE = Path(__file__).resolve().parents[2]
SORTIE = RACINE / "brand" / "svg"
POLICE = RACINE / "src" / "polices" / "nunito-latin.woff2"

# Palette validée (palette 1). Contrastes mesurés par scripts/verifier-contrastes.py.
SAUGE = "#4f6f54"
SAUGE_CLAIRE = "#a9c2a6"
FOND = "#f5f7f2"
ENCRE = "#1e2a21"
ENCRE_INVERSE = "#eef2ec"

# Géométrie, en coordonnées locales : base en bas (y positif), pointe en haut, avant rotation.
BASE = (0.0, 108.0)
POINTE = (-16.0, -110.0)
DROIT = [BASE, (68.0, 64.0), (58.0, -64.0), POINTE]
GAUCHE = [BASE, (-58.0, 72.0), (-66.0, -56.0), POINTE]
# Courbe de suivi avant recalage sur la nervure : dessin normal, puis coupe petite taille.
LIGNE = [(0.0, 76.4), (-9.9, 7.07), (9.9, -12.7), (0.0, -82.0)]
LIGNE_PETITE = [(0.0, 66.0), (-11.0, 10.0), (11.0, -10.0), (0.0, -66.0)]
EPAISSEUR = 11
EPAISSEUR_PETITE = 22
# En dessous de cette taille d'affichage, on utilise la coupe petite taille.
SEUIL_PETIT = 48
# Part de la tuile occupée par le plus grand côté de la feuille (taille validée le 2026-12-08).
OCCUPATION = 0.5273
OCCUPATION_PETITE = 0.6428


def bez(p, t):
    u = 1 - t
    return tuple(u**3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t**3 * d for a, b, c, d in zip(*p))


def bord_x(p, y):
    lo, hi = 0.0, 1.0
    for _ in range(60):
        m = (lo + hi) / 2
        if bez(p, m)[1] > y:
            lo = m
        else:
            hi = m
    return bez(p, (lo + hi) / 2)[0]


def nervure(y):
    return (bord_x(DROIT, y) + bord_x(GAUCHE, y)) / 2


def n(v):
    s = f"{v:.1f}"
    return "0.0" if s == "-0.0" else s


def pt(p):
    return f"{n(p[0])} {n(p[1])}"


D_FEUILLE = (f"M{pt(BASE)} C{pt(DROIT[1])} {pt(DROIT[2])} {pt(POINTE)} "
             f"C{pt(GAUCHE[2])} {pt(GAUCHE[1])} {pt(BASE)} Z")


def d_ligne(points):
    return "M" + " L".join(pt((x + nervure(y), y)) for x, y in points)


def symbole(couleur, petit=False, ident="s"):
    """Le symbole sur un carré de 256. La courbe est un vrai creux (masque) : le logo se pose
    sur n'importe quel fond sans changer de fichier."""
    ligne = d_ligne(LIGNE_PETITE if petit else LIGNE)
    ep = EPAISSEUR_PETITE if petit else EPAISSEUR
    echelle = ' transform="translate(128 128) scale(1.1) translate(-128 -128)"' if petit else ""
    return (
        f'<defs><mask id="{ident}" maskUnits="userSpaceOnUse" x="0" y="0" width="256" height="256">'
        f'<rect width="256" height="256" fill="#fff"/>'
        f'<g transform="translate(128 132) rotate(45)"><path fill="none" stroke="#000" '
        f'stroke-width="{ep}" stroke-linecap="round" stroke-linejoin="round" d="{ligne}"/></g>'
        f'</mask></defs>'
        f'<g{echelle}><g mask="url(#{ident})" fill="{couleur}">'
        f'<g transform="translate(128 132) rotate(45)"><path d="{D_FEUILLE}"/>'
        f'<rect x="-6" y="100" width="12" height="26" rx="6"/></g></g></g>'
    )


def svg(largeur, hauteur, corps, titre):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n(largeur)} {n(hauteur)}" '
            f'role="img" aria-label="{titre}"><title>{titre}</title>{corps}</svg>\n')


def nom_en_traces(texte="Sauge", graisse=700):
    """Le nom en tracés Nunito, à la graisse demandée. Rend (chemin, largeur, hauteur des
    capitales) en unités de la police, ligne de base à y=0, y vers le bas."""
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    from fontTools.ttLib import TTFont
    from fontTools.varLib.instancer import instantiateVariableFont

    police = instantiateVariableFont(TTFont(POLICE), {"wght": graisse})
    jeu = police.getGlyphSet()
    cmap = police.getBestCmap()
    from fontTools.pens.boundsPen import BoundsPen

    x = 0
    morceaux = []
    descente = 0
    for c in texte:
        nom = cmap[ord(c)]
        stylo = SVGPathPen(jeu, ntos=lambda v: n(v))
        jeu[nom].draw(TransformPen(stylo, (1, 0, 0, -1, x, 0)))
        morceaux.append(stylo.getCommands())
        bornes = BoundsPen(jeu)
        jeu[nom].draw(bornes)
        if bornes.bounds:
            descente = max(descente, -bornes.bounds[1])
        x += police["hmtx"][nom][0]
    return " ".join(morceaux), x, police["OS/2"].sCapHeight, descente


def composition(couleur_symbole, couleur_nom, empile=False):
    d, largeur_nom, capitale, descente = nom_en_traces()
    # Le nom a la hauteur de capitale voulue : 0,47 fois le côté du symbole (réglage validé sur
    # la planche des polices : symbole 92 px, nom à 76 px de corps).
    k = (256 * 0.47) / capitale
    if empile:
        larg = max(256, largeur_nom * k)
        # Ligne de base sous le symbole ; le cadre descend jusqu'au bas du jambage du « g ».
        y_base = 256 + 40 + capitale * k
        haut = y_base + descente * k
        x_nom = (larg - largeur_nom * k) / 2
        corps = (f'<g transform="translate({n((larg - 256) / 2)} 0)">{symbole(couleur_symbole, ident="e")}</g>'
                 f'<path fill="{couleur_nom}" transform="translate({n(x_nom)} {n(y_base)}) scale({k:.5f})" d="{d}"/>')
        return larg, haut, corps
    assert 128 + capitale * k / 2 + descente * k <= 256, "le jambage sort du cadre horizontal"
    espace = 256 * 0.15
    larg = 256 + espace + largeur_nom * k
    y_base = 128 + capitale * k / 2
    corps = (symbole(couleur_symbole, ident="h")
             + f'<path fill="{couleur_nom}" transform="translate({n(256 + espace)} {n(y_base)}) '
               f'scale({k:.5f})" d="{d}"/>')
    return larg, 256, corps


def encombrement(petit):
    """Boîte englobante du symbole (feuille et queue) sur son carré de 256, mesurée sur le
    dessin et non supposée. ⚠️ Centrer la tuile sur le centre du carré décalait la feuille
    vers la gauche (relevé par painteau le 2026-12-08) : la feuille tournée n'est pas centrée
    dans son carré."""
    import math

    c = s = math.sqrt(0.5)
    pts = [bez(p, i / 200) for p in (DROIT, GAUCHE) for i in range(201)]
    # Queue : rectangle x -6..6, y 100..126, bouts arrondis (rayon 6).
    pts += [(x, y) for x in (-6.0, 6.0) for y in (100.0, 126.0)]
    pts += [(6 * math.cos(a / 20 * math.pi), 120 + 6 * math.sin(a / 20 * math.pi)) for a in range(41)]
    glob = [(128 + x * c - y * s, 132 + x * s + y * c) for x, y in pts]
    if petit:
        glob = [(128 + (x - 128) * 1.1, 128 + (y - 128) * 1.1) for x, y in glob]
    xs, ys = [p[0] for p in glob], [p[1] for p in glob]
    return min(xs), min(ys), max(xs), max(ys)


def tuile(couleur_fond, rayon, petit):
    """Icône d'application : tuile vert sauge, feuille claire, courbe en creux sur la tuile.
    La feuille est centrée sur sa boîte englobante, et occupe la même part de la tuile
    (`OCCUPATION`) quelle que soit la coupe."""
    x0, y0, x1, y1 = encombrement(petit)
    k = (OCCUPATION_PETITE if petit else OCCUPATION) * 256 / max(x1 - x0, y1 - y0)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    return (f'<rect width="256" height="256" rx="{rayon}" fill="{couleur_fond}"/>'
            f'<g transform="translate(128 128) scale({k:.4f}) translate({n(-cx)} {n(-cy)})">'
            f'{symbole(FOND, petit, ident="t")}</g>')


def fichiers():
    f = {}
    f["sauge-symbole.svg"] = svg(256, 256, symbole(SAUGE), "Sauge")
    f["sauge-symbole-petit.svg"] = svg(256, 256, symbole(SAUGE, True), "Sauge")
    f["sauge-symbole-inverse.svg"] = svg(256, 256, symbole(SAUGE_CLAIRE), "Sauge")
    f["sauge-symbole-inverse-petit.svg"] = svg(256, 256, symbole(SAUGE_CLAIRE, True), "Sauge")
    f["sauge-symbole-noir.svg"] = svg(256, 256, symbole("#000"), "Sauge")
    f["sauge-symbole-blanc.svg"] = svg(256, 256, symbole("#fff"), "Sauge")
    for nom, (cs, cn) in {"": (SAUGE, ENCRE), "-inverse": (SAUGE_CLAIRE, ENCRE_INVERSE),
                          "-noir": ("#000", "#000"), "-blanc": ("#fff", "#fff")}.items():
        f[f"sauge-horizontal{nom}.svg"] = svg(*composition(cs, cn), "Sauge")
        f[f"sauge-empile{nom}.svg"] = svg(*composition(cs, cn, empile=True), "Sauge")
    f["sauge-icone.svg"] = svg(256, 256, tuile(SAUGE, 56, False), "Sauge")
    f["sauge-favicon.svg"] = svg(256, 256, tuile(SAUGE, 48, True), "Sauge")
    return f


def main():
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("--verifier", action="store_true", help="échoue si un fichier diffère")
    arg = a.parse_args()
    attendus = fichiers()
    if arg.verifier:
        ecarts = [k for k, v in attendus.items()
                  if not (SORTIE / k).is_file() or (SORTIE / k).read_text(encoding="utf-8") != v]
        orphelins = sorted(p.name for p in SORTIE.glob("*.svg") if p.name not in attendus)
        for k in ecarts:
            print(f"différent ou absent : {k}")
        for k in orphelins:
            print(f"fichier non produit par le script : {k}")
        print(f"{len(attendus)} fichier(s), {len(ecarts) + len(orphelins)} écart(s).")
        return 1 if ecarts or orphelins else 0
    SORTIE.mkdir(parents=True, exist_ok=True)
    for k, v in attendus.items():
        (SORTIE / k).write_text(v, encoding="utf-8", newline="\n")
    print(f"{len(attendus)} fichier(s) écrits dans {SORTIE.relative_to(RACINE)}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
