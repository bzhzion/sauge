# Changelog

Toutes les évolutions notables de Sauge. Format [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/),
versions par tags `vX.Y.Z`.

## [Unreleased]

### Ajouté

- Squelette de l'application de bureau (Tauri 2, Rust), sur la recette d'Oyant desktop.
- Acceptation des conditions HAI-DEF de Google avant le premier téléchargement du modèle.
- Téléchargement de MedGemma 2 E4B et de son projecteur de vision, avec reprise, révision
  épinglée, empreinte SHA-256 vérifiée et fichier de mentions.
- Moteur `llama-server` (llama.cpp b13043, version processeur) embarqué, lancé sur
  `127.0.0.1` avec une clé tirée à chaque démarrage.
- Repère des mots d'urgence avant toute question au modèle : renvoi vers le 15, le 112 et le 3114.
- Premier écran de questions, avec consigne « organiseur, jamais diagnostic ».
- Tests réels, ignorés par défaut : téléchargement complet du modèle (`telechargement_reel`) et
  démarrage du moteur avec deux questions (`reponse_reelle`).
- Contrôle des contrastes WCAG 2.2 AA (`scripts/verifier-contrastes.py`) et CI Linux.
