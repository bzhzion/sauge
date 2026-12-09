# Sauge

Organiseur de santé familiale qui fonctionne entièrement sur l'ordinateur : aucune donnée de
santé ne quitte le foyer. Application de bureau pour Windows et Linux, sur le modèle MedGemma 2
de Google exécuté en local par llama.cpp.

⛔ **Sauge n'est pas un dispositif médical.** Il range, résume, explique et prépare les questions
pour le médecin. Il ne pose aucun diagnostic et ne recommande aucun traitement. Cette règle vaut
pour chaque fonction ajoutée.

## Installer

- **Windows** (10 et 11, x64) : [Sauge-Setup-x64.exe](https://dl.breizhzion.com/sauge/Sauge-Setup-x64.exe),
  installateur signé.
- **Debian, Ubuntu** : dépôt apt de BREIZHZION (`apt.breizhzion.com`), paquet `sauge`, ou le
  [.deb](https://dl.breizhzion.com/sauge/Sauge-Linux-x64.deb) seul.
- **Autres Linux** : [AppImage](https://dl.breizhzion.com/sauge/Sauge-Linux-x64.AppImage).

Au premier lancement, Sauge télécharge le modèle (environ 6 Go), une seule fois. Ensuite, il
fonctionne sans Internet. Ce que Sauge fait des données : [PRIVACY.md](PRIVACY.md).

## Développer

```sh
python scripts/preparer-moteur.py      # moteur llama-server embarqué (ignoré par git)
npm install
npm run tauri dev
```

Contrôles, à relancer plutôt qu'à croire :

```sh
python scripts/verifier-contrastes.py  # WCAG 2.2 AA
cd src-tauri && cargo fmt --check && cargo clippy --all-targets && cargo test
```

Installateur Windows local (la publication passe par un tag, voir « Versions ») :

```sh
python scripts/preparer-moteur.py      # moteur elague, runtime Visual C++, licence, controle
npm run tauri build                    # src-tauri/target/release/bundle/nsis/*-setup.exe
python scripts/dependances_windows.py src-tauri/moteur  # a relancer plutot qu'a croire
```

Une fois par clone : `git config core.hooksPath .githooks`.

## Modèle

MedGemma 2 relève des conditions
[Health AI Developer Foundations](https://developers.google.com/health-ai-developer-foundations/terms)
de Google. Sauge ne redistribue pas les poids : l'application les télécharge chez l'utilisateur,
après acceptation explicite de ces conditions.

## Fiches vérifiées

Le modèle répond à partir de fiches de santé vérifiées (MedlinePlus, traduites et relues),
construites, contrôlées et signées par un outil séparé, qui n'est pas public. Sauge embarque un
socle (`src-tauri/corpus/socle.sqlite`, les fiches d'examens) et télécharge la base complète
depuis `dl.breizhzion.com/sauge-corpus/`, avec le modèle puis à la demande. Chaque base est
vérifiée par sa signature Ed25519 avant d'être installée. Sources : `src-tauri/corpus/SOURCES.md`.

## Versions

La version vit dans les tags git (`vX.Y.Z`), jamais dans les manifestes, figés à `0.0.0`.
Chaque changement de code ajoute une ligne sous `## [Unreleased]` dans `CHANGELOG.md`.

Un tag `vX.Y.Z` lance `.github/workflows/release.yml` : installateur Windows signé, `.deb` et
AppImage construits sous Debian 12, release GitHub, dépôt apt et `dl.breizhzion.com/sauge/`
(nom fixe, copie versionnée de l'installateur Windows, `latest.json`).

## Licence

[BZ-1.1](LICENSE.md), BREIZHZION. Le moteur llama.cpp est sous licence MIT (texte livré avec
le moteur). Le modèle MedGemma 2 n'est pas redistribué.
