"""Dependances DLL des executables Windows de Sauge, lues dans leur table d'import.

⛔ **Le defaut que ce module rend visible ne se voit sur AUCUNE machine de developpement.**
Le moteur llama.cpp importe `msvcp140.dll` et `vcruntime140.dll`, et `sauge.exe` importe
`vcruntime140.dll` : Windows n'en fournit aucune, l'archive de llama.cpp non plus. Un poste de
developpement les a toujours (Visual Studio, ou n'importe quel logiciel les a posees). Sur un
Windows neuf, le moteur ne demarre pas et le message nomme une DLL, rien d'autre. Defaut deja paye
par Oyant le 2026-09-17 (docs/oyant-desktop.md d'admin).

Regle de verification : dans un dossier, chaque DLL importee par un `.exe` ou une `.dll` doit
etre presente dans ce MEME dossier, sauf si Windows la fournit. Windows cherche une DLL d'abord
dans le dossier de l'executable LANCE : celui de `sauge.exe` pour l'application, `moteur/` pour
`llama-server.exe`.

⚠️ « Fournie par Windows » ne veut pas dire « presente dans System32 » : le runtime Visual C++
y est souvent, pose par un autre logiciel. Il est donc exclu explicitement (`RUNTIME_VCPP`).

⚠️ `vulkan-1.dll` vient du pilote de la carte graphique et peut manquer : c'est permis
seulement parce que `ggml-vulkan.dll`, la seule a l'importer, est chargee A LA DEMANDE par
llama.cpp et jamais importee. Le controle verifie aussi cette condition, sans quoi un PC sans
pilote Vulkan ne demarrerait pas le moteur du tout, au lieu de retomber sur le processeur.

Usage (Windows) :
  python scripts/dependances_windows.py DOSSIER [DOSSIER...]   sort en 1 si un dossier est ouvert
"""

import os
import struct
import sys
from pathlib import Path

# Redistribuable Visual C++ : jamais fourni par Windows, a livrer avec l'application.
RUNTIME_VCPP = {
    "msvcp140.dll",
    "msvcp140_1.dll",
    "msvcp140_2.dll",
    "vcruntime140.dll",
    "vcruntime140_1.dll",
    "vcomp140.dll",
    "concrt140.dll",
}

# Fournie par le pilote graphique, permise absente a la condition ci-dessus.
PILOTE_VULKAN = "vulkan-1.dll"
CHARGEE_A_LA_DEMANDE = "ggml-vulkan.dll"


def imports(chemin: Path) -> list[str]:
    """Noms des DLL de la table d'import d'un executable PE (32 ou 64 bits)."""
    b = chemin.read_bytes()
    pe = struct.unpack_from("<I", b, 0x3C)[0]
    if b[pe : pe + 4] != b"PE\0\0":
        raise ValueError(f"{chemin.name} n'est pas un executable PE")
    nsec = struct.unpack_from("<H", b, pe + 6)[0]
    taille_opt = struct.unpack_from("<H", b, pe + 20)[0]
    opt = pe + 24
    pe32plus = struct.unpack_from("<H", b, opt)[0] == 0x20B
    repertoire = opt + (112 if pe32plus else 96)
    rva = struct.unpack_from("<I", b, repertoire + 8)[0]
    if rva == 0:
        return []
    sections = []
    for i in range(nsec):
        s = opt + taille_opt + 40 * i
        taille_virt, va = struct.unpack_from("<II", b, s + 8)
        taille_brute, brut = struct.unpack_from("<II", b, s + 16)
        sections.append((va, max(taille_virt, taille_brute), brut))

    def decalage(r: int) -> int:
        for va, taille, brut in sections:
            if va <= r < va + taille:
                return r - va + brut
        raise ValueError(f"{chemin.name} : adresse {r:#x} hors de toute section")

    noms = []
    o = decalage(rva)
    while True:
        nom_rva = struct.unpack_from("<I", b, o + 12)[0]
        if nom_rva == 0:
            return noms
        p = decalage(nom_rva)
        noms.append(b[p : b.index(b"\0", p)].decode("ascii"))
        o += 20


def executables(dossier: Path) -> list[Path]:
    return sorted(p for p in dossier.iterdir() if p.suffix.lower() in (".exe", ".dll"))


def fournie_par_windows(nom: str, systeme: Path) -> bool:
    nom = nom.lower()
    if nom in RUNTIME_VCPP:
        return False
    return nom.startswith(("api-ms-win-", "ext-ms-win-")) or (systeme / nom).is_file()


def fermeture(dossier: Path, depart: list[str]) -> set[str]:
    """Fichiers du dossier atteints depuis `depart` en suivant les imports."""
    presents = {p.name.lower(): p for p in executables(dossier)}
    garde: set[str] = set()
    pile = [n.lower() for n in depart]
    while pile:
        nom = pile.pop()
        if nom in garde or nom not in presents:
            continue
        garde.add(nom)
        pile.extend(n.lower() for n in imports(presents[nom]))
    return garde


def ecarts(dossier: Path, systeme: Path | None = None) -> list[str]:
    """Ce qui empecherait un executable du dossier de se charger sur un Windows neuf."""
    systeme = systeme or Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32"
    presents = {p.name.lower() for p in dossier.iterdir()}
    problemes = []
    for exe in executables(dossier):
        for nom in imports(exe):
            n = nom.lower()
            if n == CHARGEE_A_LA_DEMANDE:
                problemes.append(
                    f"{exe.name} importe {nom} : un PC sans pilote Vulkan ne chargerait plus rien"
                )
            elif n in presents or n == PILOTE_VULKAN:
                continue
            elif not fournie_par_windows(n, systeme):
                problemes.append(f"{exe.name} importe {nom}, absente du dossier {dossier}")
    return problemes


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    total = 0
    for argument in sys.argv[1:]:
        dossier = Path(argument)
        trouves = ecarts(dossier)
        nombre = len(executables(dossier))
        if nombre == 0:
            print(f"{dossier} : aucun executable, rien n'a ete controle")
            total += 1
            continue
        for ligne in trouves:
            print(f"ECART  {ligne}")
        print(f"{dossier} : {nombre} executable(s), {len(trouves)} ecart(s)")
        total += len(trouves)
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
