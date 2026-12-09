"""Prepare src-tauri/moteur/ : le llama-server embarque par l'installateur.

Version VULKAN de ggml-org, qui contient AUSSI tous les moteurs processeur (`ggml-cpu-*`) :
llama.cpp charge ses moteurs a la demande, donc une machine sans carte graphique compatible
retombe sur le processeur, et une seule archive sert partout. Mesure du 2026-12-07 sur une GTX
1060 6 Go : 3 s par reponse au lieu de 135 s sur le processeur (voir docs/sauge.md d'admin).

Meme recette qu'Oyant (scripts/preparer-moteur-embarque.py) : une version de llama.cpp
EPINGLEE, son empreinte attendue ecrite ici, et rien de versionne dans le depot.

Usage : python scripts/preparer-moteur.py [windows|linux]
Sans argument, la plateforme de la machine.

⚠️ Pour monter de version : relever le nom et l'empreinte sur l'API GitHub
(`/repos/ggml-org/llama.cpp/releases/tags/<tag>`, champ `digest`), jamais de memoire.
⚠️ `releases/latest` de llama.cpp ne rend PAS la derniere version : les builds `bNNNNN` sont
publies en pre-version, et `latest` pointe sur un tag sans binaires (releve du 2026-12-07).

Windows, trois etapes de plus, et leur raison :

1. **Elagage** : l'archive contient toute la boite a outils de llama.cpp (bancs d'essai,
   quantification, synthese vocale...). On ne garde que `llama-server.exe`, les moteurs charges a
   la demande (`ggml-cpu-*`, `ggml-vulkan`) et ce qu'ils importent, lu dans leur table d'import,
   jamais choisi a la main : une DLL oubliee ne ferait planter le moteur qu'au lancement.
2. **Runtime Visual C++** (`msvcp140`, `vcruntime140`, `vcruntime140_1`) : ni Windows ni l'archive
   ne le fournissent, et l'installateur tourne sans elevation (`installMode: currentUser`), donc
   sans redistribuable machine. Copie a cote du moteur (`moteur/`) et a cote de `sauge.exe`
   (`src-tauri/runtime/`, pose par `tauri.windows.conf.json`). Defaut paye par Oyant le
   2026-09-17 : invisible sur un poste de developpement, ou ces DLL sont toujours presentes.
3. **Controle** (`dependances_windows.py`) : chaque DLL importee doit etre dans le dossier ou
   fournie par Windows. Le script echoue sinon.

L'avis de licence MIT de llama.cpp, que l'archive ne contient pas, est recupere a la source et
pose a cote du moteur (meme methode qu'Oyant : jamais reconstitue de memoire).

Idempotent : un dossier deja prepare pour la meme version et la meme recette n'est pas retouche.
"""

import hashlib
import io
import os
import shutil
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dependances_windows as dep  # noqa: E402

VERSION = "b13043"
BASE = f"https://github.com/ggml-org/llama.cpp/releases/download/{VERSION}/"

ARCHIVES = {
    "windows": (
        f"llama-{VERSION}-bin-win-vulkan-x64.zip",
        "d5a066fc096a97da4e26a37050bdcdaa18404f596dc59d147a771db0be13fc87",
    ),
    "linux": (
        f"llama-{VERSION}-bin-ubuntu-vulkan-x64.tar.gz",
        "4345cc6eb7cfb0876c3270a38610a909e25d4ad70f1f1080a384516212a0d182",
    ),
}

RACINE = Path(__file__).resolve().parent.parent
DESTINATION = RACINE / "src-tauri" / "moteur"
RUNTIME = RACINE / "src-tauri" / "runtime"
TEMOIN = DESTINATION / "VERSION.txt"
# Change quand la preparation change, pour qu'un dossier prepare par l'ancienne recette soit refait.
RECETTE = "elague+vcpp+licence"

# Charges a la demande par llama.cpp, donc absents des tables d'import : a garder en plus.
CHARGES_A_LA_DEMANDE = ("ggml-cpu-", "ggml-vulkan")
RUNTIME_MOTEUR = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
# `sauge.exe` n'importe que ces deux-la (table d'import relevee le 2026-12-08).
RUNTIME_APPLICATION = ["vcruntime140.dll", "vcruntime140_1.dll"]

URL_LICENCE = f"https://raw.githubusercontent.com/ggml-org/llama.cpp/{VERSION}/LICENSE"
NOM_LICENCE = "LICENSE-llama.cpp.txt"


def plateforme() -> str:
    if len(sys.argv) > 1:
        return sys.argv[1]
    return "windows" if sys.platform.startswith("win") else "linux"


def poser_licence() -> None:
    requete = urllib.request.Request(URL_LICENCE, headers={"User-Agent": "sauge-preparer-moteur"})
    with urllib.request.urlopen(requete, timeout=60) as r:
        texte = r.read().decode("utf-8")
    if "MIT License" not in texte or "Copyright" not in texte:
        raise SystemExit("Le texte recupere ne ressemble pas a la licence MIT de llama.cpp.")
    entete = (
        f"Moteur llama.cpp (https://github.com/ggml-org/llama.cpp), version {VERSION},\n"
        "redistribue sous licence MIT. Texte recupere a la source :\n\n"
    )
    (DESTINATION / NOM_LICENCE).write_text(entete + texte, encoding="utf-8")


def source_runtime(nom: str) -> Path | None:
    """Le repertoire de redistribution des Build Tools d'abord, les copies du systeme ensuite
    (memes binaires, meme liste de redistribution, seule la version peut differer)."""
    for edition in ("18", "2022", "2019"):
        racine = Path(
            f"C:/Program Files (x86)/Microsoft Visual Studio/{edition}/BuildTools/VC/Redist/MSVC"
        )
        if racine.is_dir():
            for version in sorted(racine.iterdir(), reverse=True):
                for crt in sorted(version.glob("x64/Microsoft.VC*.CRT")):
                    if (crt / nom).is_file():
                        return crt / nom
    systeme = Path(os.environ.get("SystemRoot", "C:/Windows")) / "System32" / nom
    return systeme if systeme.is_file() else None


def finir_windows() -> str | None:
    """Elague, pose le runtime et controle. Rend un message d'erreur, ou None."""
    depart = ["llama-server.exe"] + [
        p.name for p in DESTINATION.iterdir() if p.name.lower().startswith(CHARGES_A_LA_DEMANDE)
    ]
    garde = dep.fermeture(DESTINATION, depart)
    for p in dep.executables(DESTINATION):
        if p.name.lower() not in garde:
            p.unlink()

    RUNTIME.mkdir(parents=True, exist_ok=True)
    for nom in sorted(set(RUNTIME_MOTEUR + RUNTIME_APPLICATION)):
        source = source_runtime(nom)
        if source is None:
            return (
                f"{nom} introuvable. Installer le redistribuable Visual C++ x64, ou le composant "
                "Microsoft.VisualStudio.Component.VC.Redist.14.Latest des Build Tools."
            )
        if nom in RUNTIME_MOTEUR:
            shutil.copy2(source, DESTINATION / nom)
        if nom in RUNTIME_APPLICATION:
            shutil.copy2(source, RUNTIME / nom)

    ecarts = dep.ecarts(DESTINATION)
    if ecarts:
        return "Moteur incomplet :\n" + "\n".join(ecarts)
    return None


def extraire_tar(t: tarfile.TarFile, destination: Path) -> None:
    """Extraction qui refuse tout chemin sortant de `destination`.

    ⚠️ `extractall(filter="data")` n'existe qu'a partir de Python 3.11.4 : Debian 12 fournit
    3.11.2, et la preparation Linux y echouait (2026-12-09). Sans le filtre, on verifie chaque
    entree a la main avant d'extraire.
    """
    if hasattr(tarfile, "data_filter"):
        t.extractall(destination, filter="data")
        return
    racine = destination.resolve()
    for m in t.getmembers():
        cible = (destination / m.name).resolve()
        if racine not in cible.parents and cible != racine:
            raise SystemExit(f"Entree d'archive hors du dossier : {m.name}")
        if m.issym() or m.islnk():
            # Un lien symbolique se lit depuis son dossier, un lien physique depuis la racine.
            base = cible.parent if m.issym() else destination
            lien = (base / m.linkname).resolve()
            if racine not in lien.parents:
                raise SystemExit(f"Lien d'archive hors du dossier : {m.name} -> {m.linkname}")
        if m.isdev():
            raise SystemExit(f"Fichier special dans l'archive : {m.name}")
    t.extractall(destination)


def main() -> int:
    cible = plateforme()
    if cible not in ARCHIVES:
        print(f"Plateforme inconnue : {cible} (attendu : {', '.join(ARCHIVES)})")
        return 1
    nom, attendue = ARCHIVES[cible]
    marque = f"{VERSION} {cible} vulkan {RECETTE}"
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
            extraire_tar(t, temporaire)

    serveur = "llama-server.exe" if cible == "windows" else "llama-server"
    trouves = list(temporaire.rglob(serveur))
    if len(trouves) != 1:
        print(f"{serveur} introuvable (ou en double) dans l'archive : {trouves}")
        return 1

    shutil.rmtree(DESTINATION, ignore_errors=True)
    shutil.copytree(trouves[0].parent, DESTINATION, symlinks=True)
    shutil.rmtree(temporaire, ignore_errors=True)
    poser_licence()
    if cible == "windows":
        erreur = finir_windows()
        if erreur:
            print(erreur)
            return 1
    TEMOIN.write_text(marque + "\n", encoding="utf-8")
    print(f"Moteur pret dans {DESTINATION} ({marque}).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
