//! Corpus verifie : des fiches de sante tirees de sources sous licence ouverte, traduites en
//! francais si besoin. Elles sont construites, controlees et signees par le programme
//! `bzhzion/sauge-corpus`, qui les range dans une base SQLite.
//!
//! ⛔ Le modele de Sauge est petit et son savoir medical n'est pas fiable : un banc de vraies
//! questions (2026-12-08) l'a vu ecrire « les plaquettes sont un type de globule blanc » malgre
//! toutes les consignes. Il n'explique donc rien de memoire : le code cherche les fiches qui
//! parlent de la question, les donne au modele, et l'ecran affiche leur source.
//!
//! Deux bases possibles, de meme format :
//! - le **socle**, embarque dans l'application (les fiches d'examens de laboratoire) : Sauge
//!   marche sans rien telecharger ;
//! - la base **telechargee** (`corpus_maj.rs`), signee, plus complete, qui le remplace des
//!   qu'elle est la, sauf si elle est plus ancienne que lui.
//!
//! On cherche sur les NOMS (titre, autres noms, abreviations des laboratoires francais), jamais
//! dans le corps des fiches : « taux » ou « sang » y sont partout et ameneraient des fiches sans
//! rapport. Un mot qui nomme trop de fiches ne compte pas non plus.

use rusqlite::{Connection, MAIN_DB, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use crate::chemins;
use crate::moteur::{CONSIGNE, systeme, utilisateur};

/// Format de base que ce Sauge sait lire. ⛔ Contrat avec `sauge-corpus` (`base.py`, FORMAT) :
/// une base d'un autre format est refusee, jamais lue a moitie.
pub const FORMAT: &str = "1";

/// Socle : produit par `python -m sauge_corpus construire src-tauri/corpus/socle.sqlite --socle`.
const SOCLE: &[u8] = include_bytes!("../corpus/socle.sqlite");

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

/// Une fiche lue pour une question, et ce que l'ecran en affiche.
#[derive(Serialize, Clone, Debug)]
pub struct Fiche {
    pub cle: String,
    /// Origine a citer (« MedlinePlus, National Library of Medicine, traduites en francais »).
    pub citation: String,
    pub titre: String,
    pub url: String,
    pub mise_a_jour: String,
    /// Le texte verifie lui-meme, donne au modele et affiche tel quel : quoi que le modele en
    /// dise, l'utilisateur lit la fiche.
    pub texte: String,
}

/// Ce que l'ecran affiche sous une reponse.
pub type Source = Fiche;

/// Etat du corpus en service, pour l'ecran « Fiches verifiees ».
#[derive(Serialize, Clone, Debug)]
pub struct Etat {
    pub version: String,
    pub fiches: i64,
    pub telecharge: bool,
}

struct Base {
    c: Connection,
    etat: Etat,
}

static BASE: Mutex<Option<Base>> = Mutex::new(None);

/// Base telechargee, a cote des modeles.
pub fn chemin_telecharge() -> Result<PathBuf, String> {
    Ok(chemins::base()?.join("corpus").join("corpus.sqlite"))
}

/// Format, version et nombre de fiches d'une base ouverte ; refuse un autre format.
pub fn lire_meta(c: &Connection) -> Result<(String, i64), String> {
    let meta = |cle: &str| -> Result<String, String> {
        c.query_row("SELECT valeur FROM meta WHERE cle = ?1", [cle], |r| {
            r.get(0)
        })
        .map_err(|e| format!("Corpus illisible ({cle}) : {e}"))
    };
    let format = meta("format")?;
    if format != FORMAT {
        return Err(format!(
            "Corpus au format {format}, Sauge lit le format {FORMAT}."
        ));
    }
    let fiches = meta("fiches")?
        .parse::<i64>()
        .map_err(|e| format!("Corpus illisible (fiches) : {e}"))?;
    Ok((meta("version")?, fiches))
}

fn socle() -> Base {
    let mut c = Connection::open_in_memory().expect("SQLite en memoire");
    c.deserialize_bytes(MAIN_DB, SOCLE)
        .expect("socle du corpus illisible");
    let (version, fiches) = lire_meta(&c).expect("socle du corpus d'un autre format");
    Base {
        c,
        etat: Etat {
            version,
            fiches,
            telecharge: false,
        },
    }
}

fn telechargee() -> Result<Base, String> {
    let chemin = chemin_telecharge()?;
    if !chemin.exists() {
        return Err("absente".into());
    }
    let c = Connection::open_with_flags(
        &chemin,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Corpus telecharge : {e}"))?;
    let (version, fiches) = lire_meta(&c)?;
    Ok(Base {
        c,
        etat: Etat {
            version,
            fiches,
            telecharge: true,
        },
    })
}

/// La base en service : la telechargee si elle est lisible et pas plus ancienne que le socle
/// (un Sauge mis a jour peut embarquer un socle plus recent qu'une vieille base).
fn base() -> MutexGuard<'static, Option<Base>> {
    let mut garde = BASE.lock().unwrap_or_else(|e| e.into_inner());
    if garde.is_none() {
        let s = socle();
        *garde = Some(match telechargee() {
            Ok(t) if t.etat.version >= s.etat.version => t,
            _ => s,
        });
    }
    garde
}

/// Ferme la base en service : la prochaine lecture reprend la meilleure. Appelee avant de
/// remplacer le fichier telecharge (sous Windows, un fichier ouvert ne se remplace pas).
pub fn fermer() {
    *BASE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn etat() -> Etat {
    base().as_ref().expect("corpus").etat.clone()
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
pub fn chercher(question: &str) -> Vec<Fiche> {
    let garde = base();
    let c = &garde.as_ref().expect("corpus").c;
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
        .prepare(
            "SELECT f.cle, s.citation, f.titre, f.url, f.mise_a_jour, f.texte \
             FROM (SELECT rowid, bm25(noms) AS rang FROM noms WHERE noms MATCH ?1 \
                   ORDER BY rang LIMIT ?2) n \
             JOIN fiches f ON f.id = n.rowid JOIN sources s ON s.id = f.source \
             ORDER BY n.rang",
        )
        .expect("requete");
    req.query_map(
        rusqlite::params![utiles.join(" OR "), FICHES_MAX as i64],
        |r| {
            Ok(Fiche {
                cle: r.get(0)?,
                citation: r.get(1)?,
                titre: r.get(2)?,
                url: r.get(3)?,
                mise_a_jour: r.get(4)?,
                texte: r.get(5)?,
            })
        },
    )
    .expect("recherche")
    .filter_map(Result::ok)
    .collect()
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
        let mut citations: Vec<&str> = Vec::new();
        for f in &trouvees {
            if !citations.contains(&f.citation.as_str()) {
                citations.push(&f.citation);
            }
        }
        message.push_str(&format!(
            "Fiches vérifiées ({}) :\n\n",
            citations.join(" ; ")
        ));
        for f in &trouvees {
            message.push_str(&f.texte);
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
    (vec![systeme(CONSIGNE), utilisateur(&message)], trouvees)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cles(q: &str) -> Vec<String> {
        chercher(q).into_iter().map(|f| f.cle).collect()
    }

    #[test]
    fn le_socle_est_du_format_attendu_et_complet() {
        let s = socle();
        assert!(!s.etat.telecharge);
        assert!(s.etat.fiches >= 100, "{}", s.etat.fiches);
        let (sans_texte, sans_url): (i64, i64) =
            s.c.query_row(
                "SELECT sum(trim(texte) = ''), \
                 sum(url NOT LIKE 'https://medlineplus.gov/lab-tests/%') FROM fiches",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((sans_texte, sans_url), (0, 0));
    }

    #[test]
    fn une_base_d_un_autre_format_est_refusee() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE meta (cle TEXT PRIMARY KEY, valeur TEXT); \
             INSERT INTO meta VALUES ('format', '2'), ('version', 'x'), ('fiches', '1');",
        )
        .unwrap();
        assert!(lire_meta(&c).unwrap_err().contains("format 2"));
    }

    #[test]
    fn aucun_tiret_cadratin() {
        let n: i64 = socle()
            .c
            .query_row(
                "SELECT count(*) FROM fiches WHERE instr(texte, ?1) OR instr(titre, ?1)",
                [char::from_u32(0x2014).unwrap().to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn trouve_un_examen_par_son_nom_francais() {
        assert_eq!(
            cles("que veut dire NFS sur mon analyse ?")[0],
            "complete-blood-count-cbc"
        );
        assert!(cles("mon taux de plaquettes est bas").contains(&"platelet-tests".to_string()));
        assert_eq!(
            cles("c'est quoi la TSH")[0],
            "tsh-thyroid-stimulating-hormone-test"
        );
        assert_eq!(cles("Ferritine à 300")[0], "ferritin-blood-test");
    }

    #[test]
    fn les_accents_ne_comptent_pas() {
        assert_eq!(cles("creatinine")[0], "creatinine-test");
        assert_eq!(cles("CRÉATININE")[0], "creatinine-test");
    }

    #[test]
    fn un_mot_generique_n_amene_aucune_fiche() {
        assert!(cles("j'ai fait une prise de sang, que veut dire mon dosage ?").is_empty());
        assert!(cles("quel temps fera-t-il demain").is_empty());
        // Debut de mot : « dire » ne doit pas trouver la bilirubine « directe ».
        assert!(cles("que veut dire ceci ?").is_empty());
        assert!(cles("et pour le reste ?").is_empty());
        // Les valeurs de la personne ne cherchent pas : « 9 » trouvait le CA 19-9.
        assert!(cles("mon taux est a 9 et 1 sur mes analyses").is_empty());
        assert!(cles("I have a question").is_empty());
        assert!(cles("12.5 mg/mmol").is_empty());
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
            println!("{} : {:?}", v["id"], cles(v["question"].as_str().unwrap()));
        }
    }

    #[test]
    fn la_consigne_porte_les_fiches_et_l_ecran_leurs_sources() {
        let (messages, sources) = preparer("Que veut dire ferritine ?");
        assert_eq!(messages[0]["content"], CONSIGNE);
        let message = messages[1]["content"].as_str().unwrap();
        assert!(message.starts_with(
            "Fiches vérifiées (MedlinePlus, National Library of Medicine, traduites en \
             français) :\n\n## Dosage de la ferritine\nCe que c'est :\n"
        ));
        assert!(message.contains("sans rien ajouter de ta mémoire"));
        // La question vient APRES les fiches et la regle.
        assert!(message.ends_with("Question : Que veut dire ferritine ?"));
        assert_eq!(
            sources[0].url,
            "https://medlineplus.gov/lab-tests/ferritin-blood-test/"
        );
        assert!(sources[0].texte.contains("ferritine"));
        assert!(sources[0].citation.starts_with("MedlinePlus"));

        let (messages, sources) = preparer("Quel temps fera-t-il demain ?");
        assert!(sources.is_empty());
        let message = messages[1]["content"].as_str().unwrap();
        assert!(message.contains("AUCUNE fiche vérifiée"));
    }
}
