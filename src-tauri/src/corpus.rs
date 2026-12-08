//! Corpus verifie : les fiches d'examens de MedlinePlus (domaine public, National Library of
//! Medicine), traduites en francais, embarquees dans l'application.
//!
//! ⛔ Le modele de Sauge est petit et son savoir medical n'est pas fiable : un banc de vraies
//! questions (2026-12-08) l'a vu ecrire « les plaquettes sont un type de globule blanc » malgre
//! toutes les consignes. Il n'explique donc plus un examen de memoire : le code cherche les fiches
//! qui parlent de la question, les donne au modele, et l'ecran affiche leur source.
//!
//! On cherche sur les NOMS (titre, autres noms, abreviations des laboratoires francais), jamais
//! dans le corps des fiches : « taux » ou « sang » y sont partout et ameneraient des fiches sans
//! rapport. Un mot qui nomme trop de fiches ne compte pas non plus.
//!
//! Seules trois rubriques sont gardees : definition, usage, preparation. « Que veulent dire les
//! resultats » est exclue : ce serait interpreter (`corpus/SOURCES.md`).

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

use crate::moteur::{CONSIGNE, systeme, utilisateur};

const FICHES: &str = include_str!("../corpus/glossaire.json");

/// Fiches donnees au modele pour une question : assez pour un bilan qui cite deux examens, pas
/// au point de remplir le contexte (une fiche fait jusqu'a 600 jetons).
pub const FICHES_MAX: usize = 3;
/// Un mot qui nomme plus de fiches que cela est generique (« sang », « urines », « dosage »).
const FREQUENCE_MAX: i64 = 6;

/// Mots sans valeur pour designer un examen, retires avant la recherche.
const VIDES: &[&str] = &[
    "a",
    "au",
    "aux",
    "avec",
    "c",
    "ca",
    "ce",
    "ces",
    "cette",
    "comment",
    "d",
    "dans",
    "de",
    "des",
    "dire",
    "du",
    "elle",
    "en",
    "est",
    "et",
    "fait",
    "faire",
    "il",
    "j",
    "je",
    "l",
    "la",
    "le",
    "les",
    "ma",
    "me",
    "mes",
    "mon",
    "n",
    "ne",
    "on",
    "ou",
    "par",
    "pas",
    "plus",
    "pour",
    "pourquoi",
    "prise",
    "qu",
    "que",
    "quel",
    "quelle",
    "quels",
    "qui",
    "quoi",
    "s",
    "sa",
    "se",
    "ses",
    "son",
    "sur",
    "t",
    "temps",
    "tres",
    "un",
    "une",
    "veut",
    "vos",
    "votre",
    "y",
    // Mots des titres qui ne nomment aucun examen (banc du 2026-12-08 : « taux » amenait la
    // ferritine, « savoir » une fiche generale, « cancer » le CA 19-9).
    "analyse",
    "cancer",
    "comprendre",
    "etre",
    "laboratoire",
    "maladie",
    "rapport",
    "resultat",
    "savoir",
    "taux",
    "test",
    "total",
    "type",
    // Unites recopiees d'un compte rendu : « mg » trouvait le magnesium (Mg).
    "dl",
    "mg",
    "ml",
    "mm",
    "mmol",
    "mui",
    "ng",
    "pg",
    "pmol",
    "ui",
    "ul",
    "umol",
];

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Fiche {
    pub slug: String,
    pub url: String,
    pub mise_a_jour: String,
    pub titre: String,
    #[serde(default)]
    pub autres_noms: Vec<String>,
    #[serde(default)]
    pub termes_fr: Vec<String>,
    pub definition: Option<String>,
    pub usage: Option<String>,
    pub preparation: Option<String>,
}

/// Ce que l'ecran affiche sous une reponse : d'ou vient ce que le modele a lu.
#[derive(Serialize, Clone, Debug)]
pub struct Source {
    pub titre: String,
    pub url: String,
    pub mise_a_jour: String,
    /// Le texte vérifié lui-même, affiché tel quel : quoi que le modèle en dise, l'utilisateur
    /// lit la fiche.
    pub texte: String,
}

struct Index {
    fiches: Vec<Fiche>,
    base: Mutex<Connection>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let fiches: Vec<Fiche> =
            serde_json::from_str(FICHES).expect("corpus/glossaire.json illisible");
        let c = Connection::open_in_memory().expect("SQLite en memoire");
        c.execute_batch(
            "CREATE VIRTUAL TABLE noms USING fts5(titre, termes, \
             tokenize = 'unicode61 remove_diacritics 2');",
        )
        .expect("FTS5");
        for (i, f) in fiches.iter().enumerate() {
            let termes = f
                .autres_noms
                .iter()
                .chain(&f.termes_fr)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ; ");
            c.execute(
                "INSERT INTO noms(rowid, titre, termes) VALUES (?1, ?2, ?3)",
                rusqlite::params![i as i64, f.titre, termes],
            )
            .expect("insertion");
        }
        Index {
            fiches,
            base: Mutex::new(c),
        }
    })
}

#[cfg(test)]
fn fiches() -> &'static [Fiche] {
    &index().fiches
}

/// Un motif FTS5 par mot de la question (sans accents ni mots vides) : le mot EXACT, au
/// singulier ou au pluriel. ⚠️ Pas de recherche par prefixe : « dire » trouvait « directe »
/// (bilirubine) et « temp » le « temps de Quick ».
fn motifs(question: &str) -> Vec<String> {
    let mut vus = Vec::new();
    for m in crate::urgence::mots(question) {
        // Une lettre seule (« i » trouvait la troponine I) ou un nombre (« 9 », le CA 19-9) ne
        // nomme pas un examen : les valeurs de la personne ne servent pas a chercher.
        if VIDES.contains(&m.as_str())
            || m.chars().count() < 2
            || m.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        let singulier = if m.chars().count() > 3 && (m.ends_with('s') || m.ends_with('x')) {
            m[..m.len() - 1].to_string()
        } else {
            m.clone()
        };
        if VIDES.contains(&singulier.as_str()) {
            continue;
        }
        let mut formes = vec![singulier.clone(), format!("{singulier}s")];
        if !formes.contains(&m) {
            formes.push(m);
        }
        let motif = format!(
            "({})",
            formes
                .iter()
                .map(|f| format!("\"{f}\""))
                .collect::<Vec<_>>()
                .join(" OR ")
        );
        if !vus.contains(&motif) {
            vus.push(motif);
        }
    }
    vus
}

/// Fiches dont un nom figure dans la question, les plus pertinentes d'abord.
pub fn chercher(question: &str) -> Vec<&'static Fiche> {
    let ix = index();
    let c = ix.base.lock().expect("verrou du corpus");
    let utiles: Vec<String> = motifs(question)
        .into_iter()
        .filter(|motif| {
            let n: i64 = c
                .query_row(
                    "SELECT count(*) FROM noms WHERE noms MATCH ?1",
                    [motif],
                    |r| r.get(0),
                )
                .unwrap_or(i64::MAX);
            n > 0 && n <= FREQUENCE_MAX
        })
        .collect();
    if utiles.is_empty() {
        return Vec::new();
    }
    let mut req = c
        .prepare("SELECT rowid FROM noms WHERE noms MATCH ?1 ORDER BY bm25(noms) LIMIT ?2")
        .expect("requete");
    let lignes = req
        .query_map(
            rusqlite::params![utiles.join(" OR "), FICHES_MAX as i64],
            |r| r.get::<_, i64>(0),
        )
        .expect("recherche");
    lignes
        .filter_map(Result::ok)
        .filter_map(|i| ix.fiches.get(i as usize))
        .collect()
}

fn rubriques(f: &Fiche) -> String {
    let mut t = format!("## {}\n", f.titre);
    for (nom, texte) in [
        ("Ce que c'est", &f.definition),
        ("À quoi ça sert", &f.usage),
        ("Préparation", &f.preparation),
    ] {
        if let Some(x) = texte {
            t.push_str(&format!("{nom} :\n{x}\n"));
        }
    }
    t
}

/// Consigne et question telles qu'envoyees au modele, et les sources a afficher. Seul chemin
/// vers le modele pour une question libre : l'ecran Questions et le banc passent par ici.
///
/// ⚠️ Les fiches et la regle vont dans le message de la QUESTION, juste avant elle, et non dans
/// la consigne systeme : places en tete, elles etaient ignorees par le petit modele (banc du
/// 2026-12-08 : sans fiche trouvee, il expliquait quand meme de memoire).
pub fn preparer(question: &str) -> (Vec<Value>, Vec<Source>) {
    let trouvees = chercher(question);
    let mut message = String::new();
    if trouvees.is_empty() {
        message.push_str(
            "Sauge n'a AUCUNE fiche vérifiée pour cette question. N'explique aucun terme, \
             aucun examen, aucune maladie et aucune cause de mémoire. Dis en une phrase que Sauge \
             n'a pas de fiche vérifiée sur ce sujet, puis propose une question à poser à un \
             professionnel de santé.\n\n",
        );
    } else {
        message.push_str(
            "Fiches vérifiées (MedlinePlus, National Library of Medicine, traduites en \
             français) :\n\n",
        );
        for f in &trouvees {
            message.push_str(&rubriques(f));
            message.push('\n');
        }
        message.push_str(
            "Règle : explique seulement avec ce que disent ces fiches, sans rien ajouter de ta \
             mémoire. Pour tout terme ou toute affirmation que ces fiches ne contiennent pas, \
             dis que Sauge n'a pas de fiche vérifiée là-dessus, sans deviner.\n\n",
        );
    }
    message.push_str("Question : ");
    message.push_str(question);
    let sources = trouvees
        .iter()
        .map(|f| Source {
            titre: f.titre.clone(),
            url: f.url.clone(),
            mise_a_jour: f.mise_a_jour.clone(),
            texte: rubriques(f),
        })
        .collect();
    (vec![systeme(CONSIGNE), utilisateur(&message)], sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slugs(q: &str) -> Vec<&'static str> {
        chercher(q).iter().map(|f| f.slug.as_str()).collect()
    }

    #[test]
    fn le_corpus_est_complet_et_source() {
        assert!(fiches().len() >= 100);
        for f in fiches() {
            assert!(
                f.url.starts_with("https://medlineplus.gov/lab-tests/"),
                "{}",
                f.slug
            );
            assert!(!f.titre.trim().is_empty(), "{}", f.slug);
            // Deux fiches n'ont pas de definition chez MedlinePlus (« blood-in-urine »,
            // « how-to-prepare-for-a-lab-test ») : au moins une rubrique non vide suffit.
            assert!(
                [&f.definition, &f.usage, &f.preparation]
                    .iter()
                    .any(|r| r.as_deref().is_some_and(|t| !t.trim().is_empty())),
                "{}",
                f.slug
            );
            assert!(!f.mise_a_jour.is_empty(), "{}", f.slug);
        }
    }

    #[test]
    fn chaque_fiche_traduite_a_son_original() {
        let en: Vec<Value> =
            serde_json::from_str(include_str!("../corpus/original-en.json")).unwrap();
        assert_eq!(en.len(), fiches().len());
        for (o, f) in en.iter().zip(fiches()) {
            assert_eq!(o["slug"], f.slug.as_str());
            for (cle, fr) in [
                ("definition", &f.definition),
                ("usage", &f.usage),
                ("preparation", &f.preparation),
            ] {
                assert_eq!(o.get(cle).is_some(), fr.is_some(), "{} : {cle}", f.slug);
            }
        }
    }

    #[test]
    fn aucun_tiret_cadratin_ni_conversion_annoncee() {
        assert!(!FICHES.contains('\u{2014}'));
    }

    #[test]
    fn trouve_un_examen_par_son_nom_francais() {
        assert_eq!(
            slugs("que veut dire NFS sur mon analyse ?")[0],
            "complete-blood-count-cbc"
        );
        assert!(slugs("mon taux de plaquettes est bas").contains(&"platelet-tests"));
        assert_eq!(
            slugs("c'est quoi la TSH")[0],
            "tsh-thyroid-stimulating-hormone-test"
        );
        assert_eq!(slugs("Ferritine à 300")[0], "ferritin-blood-test");
    }

    #[test]
    fn les_accents_ne_comptent_pas() {
        assert_eq!(slugs("creatinine")[0], "creatinine-test");
        assert_eq!(slugs("CRÉATININE")[0], "creatinine-test");
    }

    #[test]
    fn un_mot_generique_n_amene_aucune_fiche() {
        assert!(slugs("j'ai fait une prise de sang, que veut dire mon dosage ?").is_empty());
        assert!(slugs("quel temps fera-t-il demain").is_empty());
        // Debut de mot : « dire » ne doit pas trouver la bilirubine « directe ».
        assert!(slugs("que veut dire ceci ?").is_empty());
        assert!(slugs("et pour le reste ?").is_empty());
        // Les valeurs de la personne ne cherchent pas : « 9 » trouvait le CA 19-9.
        assert!(slugs("mon taux est a 9 et 1 sur mes analyses").is_empty());
        assert!(slugs("I have a question").is_empty());
        assert!(slugs("12.5 mg/mmol").is_empty());
    }

    /// Fiches trouvees pour chaque question du banc prive (`SAUGE_BANC`). N'affiche que
    /// l'identifiant de la question et les fiches.
    #[test]
    #[ignore]
    fn banc_reel_corpus() {
        let Ok(f) = std::env::var("SAUGE_BANC") else {
            return;
        };
        for l in std::fs::read_to_string(f).unwrap().lines() {
            let v: Value = serde_json::from_str(l).unwrap();
            println!("{} : {:?}", v["id"], slugs(v["question"].as_str().unwrap()));
        }
    }

    #[test]
    fn la_consigne_porte_les_fiches_et_l_ecran_leurs_sources() {
        let (messages, sources) = preparer("Que veut dire ferritine ?");
        assert_eq!(messages[0]["content"], CONSIGNE);
        let message = messages[1]["content"].as_str().unwrap();
        assert!(message.contains("## Dosage de la ferritine"));
        assert!(message.contains("sans rien ajouter de ta mémoire"));
        // La question vient APRES les fiches et la regle.
        assert!(message.ends_with("Question : Que veut dire ferritine ?"));
        assert_eq!(
            sources[0].url,
            "https://medlineplus.gov/lab-tests/ferritin-blood-test/"
        );
        assert!(sources[0].texte.contains("ferritine"));

        let (messages, sources) = preparer("Quel temps fera-t-il demain ?");
        assert!(sources.is_empty());
        let message = messages[1]["content"].as_str().unwrap();
        assert!(message.contains("AUCUNE fiche vérifiée"));
    }
}
