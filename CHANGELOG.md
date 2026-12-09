# Changelog

Toutes les évolutions notables de Sauge. Format [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/),
versions par tags `vX.Y.Z`.

## [Unreleased]

## [0.1.0] - 2026-12-09

### Ajouté

- Publication sur tag : installateur Windows signé, `.deb` et AppImage construits sous Debian 12,
  release GitHub, dépôt apt (`sauge`) et `dl.breizhzion.com/sauge/` (nom fixe, copie versionnée
  de l'installateur, `latest.json`), chaque URL publique relue et comparée à l'artefact.
  Éprouvée par un déclenchement manuel avant le premier tag.
- Licence BZ-1.1, politique de confidentialité (`PRIVACY.md`) écrite d'après le code.
- Squelette de l'application de bureau (Tauri 2, Rust), sur la recette d'Oyant desktop.
- Acceptation des conditions HAI-DEF de Google avant le premier téléchargement du modèle.
- Téléchargement de MedGemma 2 E4B et de son projecteur de vision, avec reprise, révision
  épinglée, empreinte SHA-256 vérifiée et fichier de mentions.
- Moteur `llama-server` (llama.cpp b13043, version processeur) embarqué, lancé sur
  `127.0.0.1` avec une clé tirée à chaque démarrage.
- Repère des mots d'urgence avant toute question au modèle : renvoi vers le 15, le 112 et le 3114.
- Premier écran de questions, avec consigne « organiseur, jamais diagnostic ».
- Tests réels, ignorés par défaut : téléchargement complet du modèle (`telechargement_reel`) et
  démarrage du moteur avec deux questions (`reponse_reelle`), et lecture d'un dossier de vrais
  comptes rendus (`lecture_reelle`, `SAUGE_DOCS_ESSAI`), qui n'affiche que des compteurs.
- Bancs de vraies questions de patients, ignorés par défaut et hors du dépôt (`SAUGE_BANC`) :
  `banc_reel_urgence` pour le repère d'urgence, `banc_reel` pour les réponses du modèle, écrites
  dans un fichier privé (`SAUGE_BANC_SORTIE`).
- Contrôle des contrastes WCAG 2.2 AA (`scripts/verifier-contrastes.py`) et CI Linux.
- Base du foyer (SQLite locale) : un dossier par personne, avec consentement obligatoire
  (la personne elle-même, ou son représentant légal).
- Documents : import de PDF et de photos (type vérifié par signature), copie dans le dossier de
  Sauge, aperçu, ouverture, suppression.
- Lecture d'une analyse par le modèle : il recopie le texte imprimé, le code découpe dates,
  nombres et références ; rien n'est enregistré sans relecture à côté du document.
- Courbes par analyse, avec la plage de référence imprimée par le laboratoire et un tableau
  équivalent pour les lecteurs d'écran.
- Résumé simple d'un compte rendu, en flux, enregistré avec le document.
- Journal de symptômes, rappels (rendez-vous, renouvellement d'ordonnance, vaccin) et accueil
  des rappels des 30 prochains jours.
- Fiche de consultation imprimable : identité, dernières analyses, journal des 90 jours et
  questions ; aide à formuler les questions, que l'utilisateur coche avant de les garder.
- Questions libres en flux, avec le repère d'urgence avant le modèle, et ajout d'une question
  à la fiche d'une personne.
- Sauvegarde chiffrée de tout le foyer (age, phrase d'au moins 12 caractères), vérifiée par
  relecture avant d'être déclarée faite, et restauration qui garde l'état précédent à côté.

- Identité visuelle : logo (feuille de sauge dont la nervure est une courbe de suivi), coupe
  petite taille, versions inverse et une couleur, compositions horizontale et empilée, icône
  d'application et favicon. Tout est produit par `brand/build/generer.py`, contrôlé en CI.
- Police Nunito embarquée (OFL), sans chargement depuis Internet.
- Corpus vérifié de 113 fiches d'examens de laboratoire MedlinePlus (National Library of
  Medicine, domaine public), traduites en français et relues trois fois, avec le lien vers la
  fiche d'origine et sa date. Seules les rubriques « ce que c'est », « à quoi ça sert » et
  « préparation » sont gardées : la rubrique qui interprète les résultats est exclue.
- Recherche des fiches par nom d'examen (SQLite FTS5 en mémoire, sans accents), qui ignore les
  mots trop généraux, les unités et les nombres.
- Sous chaque réponse, les fiches lues sont dépliables en texte intégral, avec leur source.
- `scripts/corpus-medlineplus.py` (extraction, assemblage, vérification) et son contrôle en CI :
  mêmes fiches que l'original, mêmes rubriques, chaque nombre de l'original présent. Déplacés
  depuis dans `bzhzion/sauge-corpus`.
- Banc `banc_reel_corpus` : quelles fiches chaque vraie question amène.
- Avis de licence MIT de llama.cpp livré avec le moteur, récupéré à la source.
- `scripts/dependances_windows.py` : chaque DLL importée par l'application et par le moteur est
  livrée avec eux, ou fournie par Windows. Le script de préparation du moteur échoue sinon.
- Garde-fou au démarrage : un binaire compilé sans `npm run tauri build` refuse de s'ouvrir sur
  une page « localhost refused to connect ».
- Mise à jour des fiches vérifiées : écran « Fiches vérifiées » (version en service, recherche
  et téléchargement d'une nouvelle version, toujours à la demande), et téléchargement de la
  dernière version avec le modèle. La base est signée (Ed25519) : Sauge refuse une signature
  fausse, un format inconnu, une version plus ancienne, un fichier dont la taille ou
  l'empreinte diffère du manifeste, et une décompression plus longue qu'annoncé. Rien n'est
  remplacé avant le dernier contrôle, et aucune donnée du foyer n'est envoyée.
- Sous chaque réponse, la source de chaque fiche lue.

### Modifié

- Icônes de l'application refaites depuis le logo, avec la coupe petite taille à 48 px et moins.
- Bandeau : logo et nom en Nunito.
- Le contrôle des contrastes couvre aussi les couleurs du logo et signale toute dérive entre le
  logo et l'interface.
- Moteur en version Vulkan (carte graphique, repli automatique sur le processeur), sans
  raisonnement caché, avec une requête de préchauffage au démarrage.
- Interface : barre latérale du foyer et onglets par personne (motif ARIA « tabs »).
- Consigne du modèle revue sur un banc de 41 vraies questions : plus de « Bonjour, je suis
  Sauge », plus de rappel du 15 hors urgence, aucun adjectif de jugement ni catégorie
  (« anémie », « prédiabète ») sur une valeur de la personne, aucune plage de référence de
  mémoire ni conversion d'unité, et des explications générales là où il refusait tout.
- Les questions libres sont répondues à partir des fiches vérifiées, et plus de la mémoire du
  modèle. Sans fiche, Sauge le dit et propose une question pour le professionnel de santé
  (la mémoire du modèle confondait les plaquettes avec des globules blancs).
- Le corpus vit dans son propre dépôt (`bzhzion/sauge-corpus`), qui le contrôle et le publie.
  Sauge embarque les fiches d'examens en secours (base SQLite `corpus/socle.sqlite`, même
  format que la base téléchargée), et lit la base téléchargée dès qu'elle est plus récente.
- Moteur Windows élagué à ce que `llama-server` charge vraiment, lu dans les tables d'import :
  26 fichiers au lieu de 52, 90 Mo au lieu de 106. Installateur Windows : 19,4 Mio.

### Corrigé

- Une seule erreur réseau passagère (DNS qui ne répond pas, coupure, 429 ou 5xx) faisait
  échouer le téléchargement du modèle. Il reprend désormais depuis le fichier partiel, jusqu'à
  5 essais avec une attente qui double.
- Pendant la mise en route, le texte des conditions s'affichait dans une colonne étroite à
  gauche : le menu masqué laissait le contenu dans la colonne qui lui est réservée.
- Le repère d'urgence laissait passer un désespoir dit sans « mourir » ni « suicide » (« la
  vie n'a plus de sens », « pourquoi continuer à vivre », « fatigué de vivre », « envie de
  disparaître ») : la question allait au modèle au lieu d'afficher le 3114. Relevé sur un
  second banc de vraies questions jamais vues.
- La préparation du moteur Linux échouait sous Debian 12 (Python 3.11.2, sans le filtre
  d'extraction des archives) : chaque entrée est vérifiée à la main avant d'extraire.
- Le moteur restait en mémoire (environ 6 Go) après la fermeture de Sauge : il est arrêté à la
  sortie, et sous Windows rattaché à un objet Job qui le tue aussi sur un plantage ou un arrêt
  forcé de Sauge. Sous Linux, seul l'arrêt à la sortie existe pour l'instant.
- Sur un Windows neuf, ni le moteur ni l'application ne démarraient : le runtime Visual C++
  (`msvcp140`, `vcruntime140`) n'était pas livré. Il l'est, à côté de chacun.
- La construction de l'installateur échouait : `@tauri-apps/api` avait glissé en 2.13, la crate
  `tauri` est en 2.11. Le paquet npm est épinglé sur la version de la crate.
- Avec la base complète (1 130 fiches), un mot fréquent ne trouvait plus rien : « diabète »
  nomme 15 fiches et était ignoré. Une fiche dont la question donne un nom en entier (titre ou
  nom de recherche) passe désormais en tête, la plus précise d'abord : « diabète » amène
  « Diabète », « cancer du sein » amène « Cancer du sein », « crise cardiaque » l'infarctus.
- Un mot isolé de la question amenait une fiche qu'elle ne nommait pas (« in » trouvait
  « in utero », « do » le dos, une lettre seule l'héroïne). Seules restent les fiches dont la
  question donne un nom en entier : mieux vaut « pas de fiche » qu'une fiche hors sujet. Une
  lettre seule ne compte que liée au mot d'avant (« vitamine A »), et le sigle « AIT » ne nomme
  plus l'accident ischémique transitoire (« ait » est une forme d'avoir), son nom en entier si.
- Les tests de recherche lisaient la base téléchargée du poste quand elle existait : ils lisent
  le socle.
- Une réponse pouvait boucler sans fin (la même phrase 34 fois, jusqu'à 6 minutes) : la réponse
  est arrêtée dès qu'une même ligne revient une troisième fois, et plafonnée à 2 048 jetons.
  Dans les deux cas, elle le dit à la fin.
- Une valeur donnée en g/L était posée à côté des repères d'une fiche en mg/dL, sans
  avertissement (un LDL à 2,01 g/L à côté de « moins de 100 : optimal »). Quand la question et
  les fiches n'emploient pas la même unité, la réponse commence par le dire : les repères ne se
  comparent pas tels quels, rien n'est converti, un professionnel lit les résultats.
- Trois longues fiches de la base complète dépassaient le contexte du moteur : le texte des
  fiches envoyées est limité à 12 000 caractères ; une fiche qui ne tient plus est sautée.
- « Cœur », « œdème » et « œsophage » ne trouvaient aucune fiche : la question perdait la
  ligature « œ », que l'index garde.
- « J'ai » amenait une fiche dont le titre contient « ai-je » : les formes d'« avoir » et
  d'« être » sont des mots vides.

- Une valeur d'analyse n'est jamais convertie d'unité : la valeur, l'unité et les références
  restent celles du laboratoire (5,8 mmol/L s'affichait « 1,045 g/L »).
- `tauri dev` ne trouvait pas le moteur : avec la disposition récente de Cargo, les ressources
  sont recopiées un niveau trop bas. En développement, le dossier source sert de repli.
- Vite ne surveille plus `src-tauri`, où il butait sur des exécutables verrouillés (EBUSY).
- Plugins npm `opener` et `dialog` alignés sur les versions des crates.
- Les champs date s'affichaient au format de la langue du système (`mm/jj/aaaa` sur un Windows
  anglais) : la fenêtre est forcée en français (`--lang=fr-FR`).
- Un PDF de laboratoire avec du texte était annoncé comme « un scan » quand `pdf-extract`
  échouait sur sa table de caractères : `lopdf` prend le relais.
- Un compte rendu de plusieurs pages débordait du contexte du modèle et la lecture sortait
  coupée : le texte garde ses pages et se lit par paquets de pages entières.
- Une lecture occupait le moteur plusieurs minutes puis échouait : malgré `--reasoning off`, le
  modèle ouvrait sa réflexion cachée et y passait tout son budget, réponse vide. Le moteur part
  avec `--reasoning-budget 0`, la réponse est plafonnée (lignes et jetons), et une réponse coupée
  donne un message clair.
- La feuille était décalée vers la gauche dans l'icône d'application : elle est maintenant
  centrée sur sa boîte englobante, mesurée sur le dessin.
- Les titres de section sans valeur (« HÉMOGRAMME ») ne sont plus proposés comme résultats.
- Le repère d'urgence ratait les formulations réelles (« douleur au niveau de la poitrine »,
  « je n arrive pas a respirer », « idées suicidaires ») : il combine maintenant expressions,
  racines de mots, zone du corps avec symptôme, et prise massive de comprimés. « Mal au cœur »
  (la nausée) ne déclenche pas d'alerte.
