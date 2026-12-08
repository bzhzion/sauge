# Identité de Sauge

Logo, couleurs et police de Sauge, validés par painteau le 2026-12-08. Tous les SVG de
`svg/` sont produits par `build/generer.py` : on corrige le script, jamais un fichier.

## L'idée

Une feuille de sauge, légèrement courbée, dont la nervure est une courbe de suivi : une montée,
une marche, une montée. La plante donne le nom, la courbe dit ce que fait l'outil (suivre les
analyses du foyer dans le temps). La courbe est un **creux** : le fond se voit à travers.

## Fichiers

| Fichier | Usage |
|---|---|
| `sauge-symbole.svg` | Symbole seul, à partir de 48 px |
| `sauge-symbole-petit.svg` | Coupe petite taille : **48 px et moins** (trait deux fois plus épais) |
| `sauge-symbole-inverse.svg`, `-inverse-petit.svg` | Sur fond sombre |
| `sauge-symbole-noir.svg`, `-blanc.svg` | Une seule couleur (impression, gravure, tampon) |
| `sauge-horizontal*.svg` | Symbole et nom côte à côte : usage courant |
| `sauge-empile*.svg` | Symbole au-dessus du nom : formats carrés |
| `sauge-icone.svg` | Icône d'application (tuile vert sauge) |
| `sauge-favicon.svg` | Icône à 48 px et moins (coupe petite taille sur la tuile) |

Le nom est en tracés (Nunito 700) : les SVG s'affichent sans la police installée.

## Couleurs

| Rôle | Valeur |
|---|---|
| Sauge (symbole, tuile) | `#4f6f54` |
| Fond de l'application | `#f5f7f2` |
| Encre (nom, texte) | `#1e2a21` |
| Sauge claire (symbole sur fond sombre) | `#a9c2a6` |
| Encre inverse (nom sur fond sombre) | `#eef2ec` |

Contrastes mesurés par `scripts/verifier-contrastes.py`, qui échoue aussi si une couleur du logo
s'écarte de celle de l'interface.

## Police

**Nunito** (licence SIL OFL 1.1, `src/polices/OFL.txt`), embarquée dans l'application : Sauge
ne charge rien d'Internet. Police variable, graisses 200 à 1000 ; le nom est en 700.

## Règles

- Taille minimale : 16 px pour le symbole (coupe petite taille), 24 px de haut pour la
  composition horizontale.
- Marge libre autour du logo : au moins la largeur de la queue de la feuille multipliée par
  quatre, soit 1/5 du côté du symbole.
- Ne pas : recolorer la feuille hors de la palette, remplir le creux de la courbe, ajouter une
  ombre ou un dégradé, déformer, tourner la feuille, remplacer le nom par un texte dans une
  autre police.

## Reproduire

```sh
python brand/build/generer.py              # SVG (fontTools et brotli requis)
python brand/build/generer.py --verifier   # contrôle, aussi lancé par la CI
python brand/build/icones.py               # brand/png/sauge-icone-1024.png
npm run tauri icon brand/png/sauge-icone-1024.png
python brand/build/icones.py --finir       # petites tailles en coupe petite taille
```

⚠️ `tauri icon` produit aussi des dossiers `android/` et `ios/` : l'application mobile est
prévue en v2, avec sa propre icône adaptative (zone sûre). Les supprimer d'ici là.
