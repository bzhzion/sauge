# Sauge

Organiseur de santé familiale qui fonctionne entièrement sur l'ordinateur : aucune donnée de
santé ne quitte le foyer. Application de bureau pour Windows et Linux, sur le modèle MedGemma 2
de Google exécuté en local par llama.cpp.

⛔ **Sauge n'est pas un dispositif médical.** Il range, résume, explique et prépare les questions
pour le médecin. Il ne pose aucun diagnostic et ne recommande aucun traitement. Cette règle vaut
pour chaque fonction ajoutée.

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

Installateur Windows de test (aucune publication) :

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

## Versions

La version vit dans les tags git (`vX.Y.Z`), jamais dans les manifestes, figés à `0.0.0`.
Chaque changement de code ajoute une ligne sous `## [Unreleased]` dans `CHANGELOG.md`.
