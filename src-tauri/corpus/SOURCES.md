# Corpus vérifié de Sauge

Fiches d'examens de laboratoire tirées de **MedlinePlus**, service de la National Library of
Medicine (États-Unis), traduites en français. Sauge les embarque : le modèle s'appuie sur elles
pour expliquer un examen, et l'écran affiche la fiche d'origine sous chaque réponse.

Source : MedlinePlus, National Library of Medicine, <https://medlineplus.gov/lab-tests/>.

## Licence

Les fiches d'examens (« Medical test information ») sont dans le **domaine public** : la page
<https://medlineplus.gov/about/using/usingcontent/> les range parmi les contenus libres de
réutilisation, en anglais et en espagnol. MedlinePlus demande de citer la source ; Sauge le fait
sous chaque réponse et ici. Les illustrations et l'encyclopédie A.D.A.M. de MedlinePlus ne sont
pas dans le domaine public : rien n'en est repris.

## Fichiers

| Fichier | Contenu |
|---|---|
| `original-en.json` | Les 113 fiches retenues, en anglais, trois rubriques, date de mise à jour de chaque fiche |
| `glossaire.json` | La traduction française, alignée fiche par fiche, avec les noms et abréviations des laboratoires français (`termes_fr`) |

## Ce qui est gardé, ce qui ne l'est pas

Trois rubriques par fiche : ce qu'est l'examen, à quoi il sert, comment s'y préparer.

Exclues : « que veulent dire les résultats » (ce serait interpréter les valeurs d'une personne,
ce que Sauge ne fait jamais), le déroulement, les risques, les raisons de prescrire. Exclues
aussi les fiches d'imagerie, de gestes, de dépistage psychologique et de génétique des cancers.

## Méthode

1. `python scripts/corpus-medlineplus.py extraire` télécharge les fiches (une par seconde).
2. Traduction fidèle en cinq lots, consigne commune : rien ajouté, rien retiré, nombres et
   unités recopiés sans conversion.
3. Relecture croisée par des relecteurs qui n'ont pas traduit, sur le seul critère du sens
   (contresens, omission, ajout, terme français inexact, nom de laboratoire qui désigne un
   autre examen).
4. `python scripts/corpus-medlineplus.py assembler DOSSIER` puis `verifier` (aussi en CI) :
   mêmes fiches, mêmes rubriques, sources MedlinePlus, aucun nombre de l'original perdu.

⚠️ **« Vérifié » veut dire « tiré d'une source qui fait autorité, traduit et relu », pas
« sans erreur ».** Les relecteurs ont relevé des erreurs dans l'original lui-même (un lymphome
dit « cancer de la moelle osseuse », la créatinine dite « protéine », la maladie cœliaque dite
« réaction allergique »). Règle : une erreur **manifeste** est corrigée au plus près quand le
sens voulu ne fait aucun doute (souvent dit ailleurs dans la même fiche ou dans une autre fiche
de MedlinePlus), sinon la phrase est retirée. Jamais en silence : chaque écart est consigné dans
la fiche elle-même (`phrases_ecartees` : rubrique, texte d'origine, texte retenu, raison). Les
approximations de vulgarisation (« un pourcentage de vos globules rouges » pour l'HbA1c) sont
gardées.

⚠️ Les fiches sont américaines : une préparation, un nom d'examen ou une habitude peut différer
en France. Le laboratoire du patient fait foi.

## Mise à jour

Relancer `extraire`, comparer `original-en.json` avec `git diff`, retraduire les seules fiches
changées, puis `assembler` et `verifier`.
