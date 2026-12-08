"""Corpus verifie de Sauge : fiches d'examens de MedlinePlus (domaine public, NLM).

Deux etapes, la traduction se faisant entre les deux (voir corpus/SOURCES.md) :

    python scripts/corpus-medlineplus.py extraire
        Telecharge les fiches retenues (une par seconde) et ecrit
        src-tauri/corpus/original-en.json : trois rubriques gardees, dates ISO.

    python scripts/corpus-medlineplus.py assembler DOSSIER
        Lit DOSSIER/*.fr.json (fiches traduites ou retraduites), les pose sur le glossaire en
        place, remet l'ordre de l'original, controle et ecrit src-tauri/corpus/glossaire.json.

    python scripts/corpus-medlineplus.py verifier
        Controle seul (aussi lance par la CI) : memes fiches, memes rubriques, sources
        MedlinePlus, aucun tiret cadratin, nombres de l'original presents dans la traduction.

Idempotent : relancer donne les memes fichiers.
"""
from __future__ import annotations

import datetime
import html
import json
import re
import sys
import time
import urllib.request
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
CORPUS = RACINE / "src-tauri" / "corpus"
ORIGINAL = CORPUS / "original-en.json"
GLOSSAIRE = CORPUS / "glossaire.json"
BASE = "https://medlineplus.gov/lab-tests/"
UA = "Mozilla/5.0 (compatible; sauge-corpus)"
RUBRIQUES = ("definition", "usage", "preparation")

# Examens qu'on trouve sur un compte rendu francais, plus quatre fiches generales. Exclus :
# imagerie, gestes, depistages psychologiques, genetique des cancers.
RETENUES = """
albumin-blood-test alkaline-phosphatase alt-blood-test ast-test amylase-test
ana-antinuclear-antibody-test anion-gap-blood-test antibiotic-sensitivity-test
bacteria-culture-test basic-metabolic-panel-bmp bilirubin-blood-test bilirubin-in-urine
blood-differential blood-glucose-test blood-in-urine blood-smear bun-blood-urea-nitrogen
c-reactive-protein-crp-test ca-125-blood-test-ovarian-cancer ca-19-9-blood-test-pancreatic-cancer
cea-test calcium-blood-test calcium-in-urine-test carbon-dioxide-co2-in-blood ccp-antibody-test
celiac-disease-screening chloride-blood-test cholesterol-levels complete-blood-count-cbc
comprehensive-metabolic-panel-cmp cortisol-test creatine-kinase-test creatinine-test
crystals-in-urine d-dimer-test diabetes-tests electrocardiogram electrolyte-panel
epithelial-cells-in-urine erythrocyte-sedimentation-rate-esr
estimated-glomerular-filtration-rate-egfr-and-gfr-tests estrogen-levels-test
fasting-for-a-blood-test fecal-occult-blood-test-fobt ferritin-blood-test
follicle-stimulating-hormone-fsh-levels-test gamma-glutamyl-transferase-ggt-test globulin-test
glucose-in-urine-test haptoglobin-hp-test helicobacter-pylori-h-pylori-tests hematocrit-test
hemoglobin-a1c-hba1c-test hemoglobin-test hepatitis-testing hiv-screening-test homocysteine-test
how-to-prepare-for-a-lab-test how-to-understand-your-lab-results immunoglobulins-blood-test
insulin-in-blood-test iron-tests ketones-in-blood ketones-in-urine
lactate-dehydrogenase-ldh-test lipase-tests lipoprotein-a-blood-test liver-function-tests
luteinizing-hormone-lh-levels-test magnesium-blood-test mcv-mean-corpuscular-volume
microalbumin-creatinine-ratio mpv-blood-test mucus-in-urine natriuretic-peptide-tests-bnp-nt-probnp
nitrites-in-urine parathyroid-hormone-pth-test partial-thromboplastin-time-ptt-test
phosphate-in-blood-test platelet-tests potassium-blood-test prealbumin-blood-test pregnancy-test
procalcitonin-test progesterone-test prolactin-levels prostate-specific-antigen-psa-test
protein-electrophoresis-by-immunofixation-blood-test protein-in-urine
prothrombin-time-test-and-inr-ptinr rdw-red-cell-distribution-width red-blood-cell-rbc-count
red-blood-cell-rbc-indices reticulocyte-count rheumatoid-factor-rf-test
sexually-transmitted-infection-sti-tests sodium-blood-test syphilis-tests
testosterone-levels-test thyroglobulin thyroid-antibody-tests thyroxine-t4-test
total-protein-and-albumin-globulin-a-g-ratio triglycerides-test triiodothyronine-t3-tests
troponin-test tsh-thyroid-stimulating-hormone-test uric-acid-test urobilinogen-in-urine
vitamin-b-test vitamin-d-test white-blood-count-wbc what-you-need-to-know-about-blood-testing
""".split()

# Rubriques gardees. « What do the results mean? » est exclue : elle interprete.
MOTIFS = {
    "definition": re.compile(r"^What (is|are) (a |an |the )?", re.I),
    "usage": re.compile(r"^What (is|are) (it|they) used for", re.I),
    "preparation": re.compile(r"prepare", re.I),
}


def texte(fragment: str) -> str:
    fragment = re.sub(r"<(script|style)[^>]*>.*?</\1>", "", fragment, flags=re.S)
    fragment = re.sub(r"<li[^>]*>", "\n- ", fragment)
    fragment = re.sub(r"</(p|ul|ol|div)>", "\n", fragment)
    fragment = re.sub(r"<[^>]+>", "", fragment)
    fragment = html.unescape(fragment).replace(" ", " ")
    lignes = [re.sub(r"[ \t\r]+", " ", l).strip() for l in fragment.split("\n")]
    return "\n".join(l for l in lignes if l)


def fiche(slug: str) -> dict:
    url = f"{BASE}{slug}/"
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    page = urllib.request.urlopen(req, timeout=30).read().decode("utf-8")
    maj = re.search(r"Last updated ([A-Z][a-z]+ \d{1,2}, \d{4})", page)
    sortie = {
        "slug": slug,
        "url": url,
        "mise_a_jour": datetime.datetime.strptime(maj.group(1), "%B %d, %Y").date().isoformat()
        if maj
        else "",
        "titre": texte(re.search(r"<h1[^>]*>(.*?)</h1>", page, re.S).group(1)),
    }
    morceaux = re.split(r"(<h2[^>]*>.*?</h2>)", page, flags=re.S)
    for i in range(1, len(morceaux) - 1, 2):
        h2 = texte(morceaux[i])
        for cle, motif in MOTIFS.items():
            if cle in sortie or not motif.search(h2):
                continue
            if cle == "definition" and "used for" in h2:
                continue
            sortie[cle] = texte(morceaux[i + 1].split("<h2")[0])
            break
    return sortie


def ecrire(chemin: Path, donnees: list) -> None:
    chemin.write_text(json.dumps(donnees, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def extraire() -> None:
    fiches = []
    for slug in RETENUES:
        fiches.append(fiche(slug))
        time.sleep(1)
    ecrire(ORIGINAL, fiches)
    print(len(fiches), "fiches ->", ORIGINAL)


def chiffres_en(t: str) -> set[str]:
    t = re.sub(r"(\d),(\d{3})\b", r"\1\2", t)
    return set(re.findall(r"\d+(?:\.\d+)?", t))


def chiffres_fr(t: str) -> set[str]:
    t = re.sub(r"(\d)[   ](\d{3})\b", r"\1\2", t)
    # « 1,25-dihydroxyvitamine » est un nom de molecule, pas un decimal : garder aussi les
    # chiffres bruts.
    bruts = set(re.findall(r"\d+", t))
    t = re.sub(r"(\d),(\d)", r"\1.\2", t)
    return bruts | set(re.findall(r"\d+(?:\.\d+)?", t))


def ecarts(original: list, traduites: list) -> list[str]:
    e = []
    if [o["slug"] for o in original] != [t["slug"] for t in traduites]:
        return ["les fiches ne sont pas les memes, ou pas dans le meme ordre"]
    for o, t in zip(original, traduites):
        s = o["slug"]
        if t["url"] != o["url"] or not t["url"].startswith(BASE):
            e.append(f"{s} : url")
        if t["mise_a_jour"] != o["mise_a_jour"]:
            e.append(f"{s} : date")
        for k in RUBRIQUES:
            if (k in o) != (k in t):
                e.append(f"{s} : rubrique {k}")
            elif k in o:
                # Un nombre de l'original absent de la traduction : seuil ou duree perdus,
                # ou unite convertie. « Other names » est retire de la definition.
                src = o[k].split("\nOther names:")[0]
                manquants = chiffres_en(src) - chiffres_fr(t[k])
                if manquants:
                    e.append(f"{s} : {k}, nombres absents {sorted(manquants)}")
        for k in ("autres_noms", "termes_fr"):
            if not isinstance(t.get(k), list):
                e.append(f"{s} : {k} n'est pas une liste")
    brut = json.dumps(traduites, ensure_ascii=False)
    if "—" in brut:
        e.append("tiret cadratin present")
    return e


def assembler(dossier: Path) -> None:
    original = json.loads(ORIGINAL.read_text(encoding="utf-8"))
    # Repart du glossaire en place (relu et corrige) : seules les fiches retraduites changent.
    par_slug = {}
    if GLOSSAIRE.exists():
        par_slug = {t["slug"]: t for t in json.loads(GLOSSAIRE.read_text(encoding="utf-8"))}
    for f in sorted(dossier.glob("*.fr.json")):
        for t in json.loads(f.read_text(encoding="utf-8")):
            par_slug[t["slug"]] = t
    traduites = []
    for o in original:
        t = dict(par_slug[o["slug"]])
        t["mise_a_jour"] = o["mise_a_jour"]
        cles = ["slug", "url", "mise_a_jour", "titre", "autres_noms", "termes_fr", *RUBRIQUES,
                "phrases_ecartees"]
        traduites.append({k: t[k] for k in cles if k in t})
    e = ecarts(original, traduites)
    for x in e:
        print("ECART", x)
    ecrire(GLOSSAIRE, traduites)
    print(len(traduites), "fiches ->", GLOSSAIRE)
    sys.exit(1 if e else 0)


def verifier() -> None:
    original = json.loads(ORIGINAL.read_text(encoding="utf-8"))
    traduites = json.loads(GLOSSAIRE.read_text(encoding="utf-8"))
    e = ecarts(original, traduites)
    for x in e:
        print("ECART", x)
    print(f"{len(traduites)} fiches, {len(e)} ecart(s).")
    sys.exit(1 if e else 0)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    action = sys.argv[1] if len(sys.argv) > 1 else ""
    if action == "extraire":
        extraire()
    elif action == "assembler" and len(sys.argv) == 3:
        assembler(Path(sys.argv[2]))
    elif action == "verifier":
        verifier()
    else:
        print(__doc__)
        sys.exit(2)
