"""Prepare src-tauri/moteur/ : le llama-server (version processeur) embarque par l'installateur.

Meme recette qu'Oyant (scripts/preparer-moteur-embarque.py) : une version de llama.cpp
EPINGLEE, son empreinte attendue ecrite ici, et rien de versionne dans le depot.

Usage : python scripts/preparer-moteur.py [windows|linux]
Sans argument, la plateforme de la machine.

⚠️ Pour monter de version : relever le nom et l'empreinte sur l'API GitHub
(`/repos/ggml-org/llama.cpp/releases/tags/<tag>`, champ `digest`), jamais de memoire.
⚠️ `releases/latest` de llama.cpp ne rend PAS la derniere version : les builds `bNNNNN` sont
publies en pre-version, et `latest` pointe sur un tag sans binaires (releve du 2026-12-07).

Idempotent : un dossier deja prepare pour la meme version n'est pas retouche.
"""

import hashlib
import io
import shutil
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

VERSION = "b13043"
BASE = f"https://github.com/ggml-org/llama.cpp/releases/download/{VERSION}/"

ARCHIVES = {
    "windows": (
        f"llama-{VERSION}-bin-win-cpu-x64.zip",
        "cda6bd83045242f4d1490bc7ff7bf44720db61e71175d23a67c7a86cc5d57886",
    ),
    "linux": (
        f"llama-{VERSION}-bin-ubuntu-x64.tar.gz",
        "97afa2b9ca26cbec258f5dccd9f1dc05a0d3ec2b498fef13df67a8ab12a16831",
    ),
}

RACINE = Path(__file__).resolve().parent.parent
DESTINATION = RACINE / "src-tauri" / "moteur"
TEMOIN = DESTINATION / "VERSION.txt"


def plateforme() -> str:
    if len(sys.argv) > 1:
        return sys.argv[1]
    return "windows" if sys.platform.startswith("win") else "linux"


def main() -> int:
    cible = plateforme()
    if cible not in ARCHIVES:
        print(f"Plateforme inconnue : {cible} (attendu : {', '.join(ARCHIVES)})")
        return 1
    nom, attendue = ARCHIVES[cible]
    marque = f"{VERSION} {cible}"
    if TEMOIN.is_file() and TEMOIN.read_text(encoding="utf-8").strip() == marque:
        print(f"Moteur deja pret ({marque}).")
        return 0

    print(f"Telechargement de {nom}...")
    requete = urllib.request.Request(BASE + nom, headers={"User-Agent": "sauge-preparer-moteur"})
    with urllib.request.urlopen(requete, timeout=120) as r:
        donnees = r.read()
    obtenue = hashlib.sha256(donnees).hexdigest()
    if obtenue != attendue:
        print(f"Empreinte inattendue pour {nom} : {obtenue}")
        return 1

    # Extraction dans un dossier neuf, puis on ne garde que le dossier qui contient le serveur :
    # selon la plateforme, l'archive range ses fichiers a la racine ou dans un sous-dossier.
    temporaire = DESTINATION.with_name("moteur.tmp")
    shutil.rmtree(temporaire, ignore_errors=True)
    temporaire.mkdir(parents=True)
    if nom.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(donnees)) as z:
            z.extractall(temporaire)
    else:
        with tarfile.open(fileobj=io.BytesIO(donnees), mode="r:gz") as t:
            t.extractall(temporaire, filter="data")

    serveur = "llama-server.exe" if cible == "windows" else "llama-server"
    trouves = list(temporaire.rglob(serveur))
    if len(trouves) != 1:
        print(f"{serveur} introuvable (ou en double) dans l'archive : {trouves}")
        return 1

    shutil.rmtree(DESTINATION, ignore_errors=True)
    shutil.copytree(trouves[0].parent, DESTINATION, symlinks=True)
    shutil.rmtree(temporaire, ignore_errors=True)
    TEMOIN.write_text(marque + "\n", encoding="utf-8")
    print(f"Moteur pret dans {DESTINATION} ({marque}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
