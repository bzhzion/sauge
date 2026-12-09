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
//! rapport. Un mot qui nomme trop de fiches ne cherche pas au hasard : il ne garde que les
//! fiches dont la question nomme le titre en entier (`chercher_dans`).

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
/// Texte des fiches envoye au modele, au plus. Avec la base complete, trois longs sujets font
/// environ 27 000 caracteres et depassent le contexte du moteur (8 192 jetons, dont
/// `moteur::FLUX_JETONS_MAX` reserves a la reponse). La plus longue fiche (9 159 caracteres le
/// 2026-12-09) tient seule : un test le verifie sur le socle, le banc sur la base complete.
pub const FICHES_CARACTERES_MAX: usize = 12_000;
/// Mots sans valeur pour designer un examen, retires avant la recherche.
const VIDES: &[&str] = &[
    "a", "ai", "aie", "aient", "ait", "as", "au", "aux", "avec", "avez", "avoir", "c", "ca", "ce",
    "ces", "cette", "comment", "d", "dans", "de", "des", "dire", "du", "elle", "en", "es", "est",
    "et", "etes", "fait", "faire", "il", "j", "je", "l", "la", "le", "les", "ma", "me", "mes",
    "mon", "n", "ne", "on", "ont", "ou", "par", "pas", "plus", "pour", "pourquoi", "prise", "qu",
    "que", "quel", "quelle", "quels", "qui", "quoi", "s", "sa", "se", "ses", "son", "sont", "suis",
    "sur", "t", "temps", "tres", "un", "une", "veut", "vos", "votre", "y",
    // Unites recopiees d'un compte rendu : « mg » trouvait le magnesium (Mg).
    "dl", "mg", "ml", "mm", "mmol", "mui", "ng", "pg", "pmol", "ui", "ul", "umol",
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

/// Motif FTS5 qui trouve les fiches CANDIDATES : celles dont un nom contient un vrai mot de la
/// question, au singulier ou au pluriel. Il ne retient rien : `chercher_dans` ne garde ensuite
/// que les fiches dont la question donne un nom en entier. ⚠️ Pas de recherche par prefixe :
/// « dire » trouvait « directe » (bilirubine) et « temp » le « temps de Quick ».
fn motifs(question: &str) -> Vec<String> {
    let mut vus: Vec<String> = Vec::new();
    for m in crate::urgence::mots(question) {
        // Un nombre ou une lettre seule ne suffit pas a nommer une fiche (`noms_de` exige un
        // vrai mot dans chaque nom) : inutile de chercher par eux.
        if m.chars().all(|c| c.is_ascii_digit()) || m.chars().count() < 2 {
            continue;
        }
        let Some(singulier) = mot_de_nom(&m) else {
            continue;
        };
        let mut formes = vec![
            singulier.clone(),
            format!("{singulier}s"),
            format!("{singulier}x"),
        ];
        if !formes.contains(&m) {
            formes.push(m);
        }
        // `mots` ecrit « œ » en « oe », mais l'index garde « œ » (ce n'est pas un accent pour
        // FTS5) : sans la forme liee, « cœur », « œdème » et « œsophage » ne trouvaient rien.
        for f in formes.clone() {
            if f.contains("oe") {
                formes.push(f.replace("oe", "\u{153}"));
            }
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

/// Un mot ramene a sa forme de nom (singulier), ou rien si c'est un mot grammatical. Les nombres
/// restent : « Diabète de type 1 » n'est pas nomme par « diabète de type 2 ». Les lettres seules
/// passent par `lettre`.
fn mot_de_nom(m: &str) -> Option<String> {
    if m.chars().all(|c| c.is_ascii_digit()) {
        return Some(m.to_string());
    }
    if VIDES.contains(&m) {
        return None;
    }
    let singulier = if m.chars().count() > 3 && (m.ends_with('s') || m.ends_with('x')) {
        m[..m.len() - 1].to_string()
    } else {
        m.to_string()
    };
    (!VIDES.contains(&singulier.as_str())).then_some(singulier)
}

fn lettre(m: &str) -> bool {
    m.chars().count() == 1 && !m.chars().all(|c| c.is_ascii_digit())
}

/// Les mots d'un nom (titre ou nom de recherche), qu'une question doit tous donner pour le
/// nommer. Une lettre seule ne compte qu'en fin de nom et liee au mot d'avant (« vitamine a »,
/// « hepatite c ») : seule, « H » nommait l'heroine et « i » la troponine I. Un nom sans vrai mot
/// (« CA 19-9 », « ca » etant un mot vide) ne se nomme pas : les valeurs de la personne ne
/// designent aucune fiche.
fn noms_de(texte: &str) -> Vec<String> {
    let mots = crate::urgence::mots(texte);
    let mut nom = Vec::new();
    for (i, m) in mots.iter().enumerate() {
        if lettre(m) {
            if i > 0 && i == mots.len() - 1 {
                nom.push(format!("{} {m}", mots[i - 1]));
            }
            continue;
        }
        if let Some(f) = mot_de_nom(m) {
            nom.push(f);
        }
    }
    let vrai_mot = nom.iter().any(|w| {
        w.chars().count() > 1 && !w.contains(' ') && !w.chars().all(|c| c.is_ascii_digit())
    });
    if vrai_mot { nom } else { Vec::new() }
}

/// Ce que la question donne : ses mots en forme de nom, et chaque lettre seule liee au mot
/// d'avant.
fn mots_de_question(question: &str) -> Vec<String> {
    let mots = crate::urgence::mots(question);
    let mut donnes = Vec::new();
    for (i, m) in mots.iter().enumerate() {
        let forme = if lettre(m) {
            (i > 0).then(|| format!("{} {m}", mots[i - 1]))
        } else {
            mot_de_nom(m)
        };
        if let Some(f) = forme {
            if !donnes.contains(&f) {
                donnes.push(f);
            }
        }
    }
    donnes
}

/// Fiches dont un nom figure dans la question, les plus pertinentes d'abord.
pub fn chercher(question: &str) -> Vec<Fiche> {
    let garde = base();
    chercher_dans(&garde.as_ref().expect("corpus").c, question)
}

/// Recherche dans une base ouverte : seules les fiches dont la question donne un NOM EN ENTIER
/// (le titre, ou un des noms de recherche), la plus precise d'abord. « diabète » amene la fiche
/// « Diabète » et pas « Diabète insipide », « cancer du sein » la fiche « Cancer du sein ».
///
/// ⚠️ Plus de repli sur un mot isole (banc du 2026-12-09 sur la base complete, 1 130 fiches) :
/// un mot rare de la question amenait une fiche qu'elle ne nommait pas (« in » trouvait « in
/// utero », « do » le dos, l'anglais « main » la main). Mieux vaut « pas de fiche » qu'une fiche
/// hors sujet donnee au modele.
pub(crate) fn chercher_dans(c: &Connection, question: &str) -> Vec<Fiche> {
    let question_mots = mots_de_question(question);
    // (mots du nom donne, longueur du titre, fiche)
    let mut nommees: Vec<(usize, usize, i64)> = Vec::new();
    let mut req_noms = c
        .prepare("SELECT rowid, titre, termes FROM noms WHERE noms MATCH ?1")
        .expect("requete");
    for motif in motifs(question) {
        let trouves = req_noms
            .query_map([&motif], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .expect("noms");
        for (id, titre, termes) in trouves.filter_map(Result::ok) {
            let donne = std::iter::once(titre.as_str())
                .chain(termes.split(';'))
                .map(noms_de)
                .filter(|nom| !nom.is_empty() && nom.iter().all(|m| question_mots.contains(m)))
                .map(|nom| nom.len())
                .max();
            if let Some(longueur) = donne {
                match nommees.iter_mut().find(|x| x.2 == id) {
                    Some(x) => x.0 = x.0.max(longueur),
                    None => nommees.push((longueur, titre.chars().count(), id)),
                }
            }
        }
    }
    // Le nom le plus long d'abord (le plus precis), puis le titre le plus court.
    nommees.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut ids: Vec<i64> = nommees.into_iter().map(|n| n.2).collect();
    ids.truncate(FICHES_MAX);
    let mut req = c
        .prepare(
            "SELECT f.cle, s.citation, f.titre, f.url, f.mise_a_jour, f.texte \
             FROM fiches f JOIN sources s ON s.id = f.source WHERE f.id = ?1",
        )
        .expect("requete");
    ids.into_iter()
        .filter_map(|id| {
            req.query_row([id], |r| {
                Ok(Fiche {
                    cle: r.get(0)?,
                    citation: r.get(1)?,
                    titre: r.get(2)?,
                    url: r.get(3)?,
                    mise_a_jour: r.get(4)?,
                    texte: r.get(5)?,
                })
            })
            .ok()
        })
        .collect()
}

/// Unites de concentration ecrites dans un texte (« 2.01 G/L », « 150 mg/dL »), en minuscules,
/// « µ » ecrit « u », sans doublon. Seules les formes « quantite/volume » comptent : « mg » seul
/// ou « % » ne disent pas dans quelle unite une valeur se compare.
fn unites(texte: &str) -> Vec<String> {
    const QUANTITES: &[&str] = &[
        "g", "mg", "ug", "ng", "pg", "mol", "mmol", "umol", "nmol", "pmol", "ui", "mui", "u", "mu",
        "ku", "meq", "kui",
    ];
    const VOLUMES: &[&str] = &["l", "dl", "ml", "ul"];
    let t: Vec<char> = texte.to_lowercase().replace('µ', "u").chars().collect();
    let mut vues = Vec::new();
    for (i, c) in t.iter().enumerate() {
        if *c != '/' {
            continue;
        }
        let mut a = i;
        while a > 0 && t[a - 1].is_alphabetic() {
            a -= 1;
        }
        let mut b = i + 1;
        while b < t.len() && t[b].is_alphabetic() {
            b += 1;
        }
        let quantite: String = t[a..i].iter().collect();
        let volume: String = t[i + 1..b].iter().collect();
        if QUANTITES.contains(&quantite.as_str()) && VOLUMES.contains(&volume.as_str()) {
            let u = format!("{quantite}/{volume}");
            if !vues.contains(&u) {
                vues.push(u);
            }
        }
    }
    vues
}

/// Avertissement a joindre quand la question donne une valeur dans une unite et que les fiches
/// donnent leurs reperes dans une AUTRE (banc du 2026-12-09 : un LDL a 2,01 g/L pose a cote de
/// seuils americains en mg/dL, « moins de 100 : optimal »). ⛔ Sauge ne convertit rien : il dit
/// que la comparaison est impossible.
fn ecart_d_unites(question: &str, fiches: &[Fiche]) -> Option<String> {
    let dans_question = unites(question);
    if dans_question.is_empty() {
        return None;
    }
    let mut autres: Vec<String> = Vec::new();
    for u in fiches.iter().flat_map(|f| unites(&f.texte)) {
        if !dans_question.contains(&u) && !autres.contains(&u) {
            autres.push(u);
        }
    }
    if autres.is_empty() {
        return None;
    }
    Some(format!(
        "Unités : la question donne ses valeurs en {} ; les fiches donnent des repères en {}. Ce \
         ne sont pas les mêmes unités. Ne compare AUCUNE valeur de la question à ces repères, ne \
         convertis rien, ne dis pas si une valeur est haute, basse ou normale. Écris d'abord, en \
         une phrase, que les repères des fiches sont dans une autre unité que les résultats et \
         qu'ils ne se comparent pas tels quels, puis propose de demander à un professionnel de \
         santé de lire les résultats.\n\n",
        dans_question.join(", "),
        autres.join(", ")
    ))
}

/// Fiches retenues dans l'ordre de la recherche, tant que leur texte tient dans
/// `FICHES_CARACTERES_MAX` ; une fiche trop longue pour la place restante est sautee, la
/// suivante peut encore entrer. La premiere entre toujours (aucune fiche ne depasse le budget).
fn dans_le_budget(fiches: Vec<Fiche>) -> Vec<Fiche> {
    let mut place = FICHES_CARACTERES_MAX;
    let mut retenues = Vec::new();
    for f in fiches {
        let n = f.texte.chars().count();
        if retenues.is_empty() || n <= place {
            place = place.saturating_sub(n);
            retenues.push(f);
        }
    }
    retenues
}

/// Consigne et question telles qu'envoyees au modele, et les sources a afficher. Seul chemin
/// vers le modele pour une question libre : l'ecran Questions et le banc passent par ici.
///
/// ⚠️ Les fiches et la regle vont dans le message de la QUESTION, juste avant elle, et non dans
/// la consigne systeme : places en tete, elles etaient ignorees par le petit modele (banc du
/// 2026-12-08 : sans fiche trouvee, il expliquait quand meme de memoire).
pub fn preparer(question: &str) -> (Vec<Value>, Vec<Source>) {
    let trouvees = dans_le_budget(chercher(question));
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
        if let Some(avertissement) = ecart_d_unites(question, &trouvees) {
            message.push_str(&avertissement);
        }
    }
    message.push_str("Question : ");
    message.push_str(question);
    (vec![systeme(CONSIGNE), utilisateur(&message)], trouvees)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fiches du SOCLE pour une question. ⚠️ Pas `chercher` : il prend la base telechargee du
    /// poste quand elle existe, et le test dependrait alors de la machine qui le lance.
    fn cles(q: &str) -> Vec<String> {
        chercher_dans(&socle().c, q)
            .into_iter()
            .map(|f| f.cle)
            .collect()
    }

    /// Base de meme schema que `sauge-corpus` (`base.py`), avec les fiches donnees
    /// (cle, titre, termes).
    fn base_de_test(fiches: &[(&str, &str, &str)]) -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE sources (id TEXT PRIMARY KEY, nom TEXT, citation TEXT, licence TEXT, \
             url TEXT); \
             CREATE TABLE fiches (id INTEGER PRIMARY KEY, source TEXT, cle TEXT, titre TEXT, \
             url TEXT, mise_a_jour TEXT, texte TEXT); \
             CREATE VIRTUAL TABLE noms USING fts5(titre, termes, \
             tokenize = 'unicode61 remove_diacritics 2'); \
             INSERT INTO sources VALUES ('s', 's', 's', 's', 's');",
        )
        .unwrap();
        for (i, (cle, titre, termes)) in fiches.iter().enumerate() {
            c.execute(
                "INSERT INTO fiches VALUES (?1, 's', ?2, ?3, '', '', '')",
                rusqlite::params![i as i64 + 1, cle, titre],
            )
            .unwrap();
            c.execute(
                "INSERT INTO noms(rowid, titre, termes) VALUES (?1, ?2, ?3)",
                rusqlite::params![i as i64 + 1, titre, termes],
            )
            .unwrap();
        }
        c
    }

    fn cles_dans(c: &Connection, q: &str) -> Vec<String> {
        chercher_dans(c, q).into_iter().map(|f| f.cle).collect()
    }

    /// Base complete du 2026-12-08 : « diabète » nommait 15 fiches et ne trouvait plus rien.
    #[test]
    fn un_mot_frequent_trouve_la_fiche_dont_il_nomme_le_titre() {
        let mut fiches = vec![
            ("diabete", "Diabète", ""),
            ("diabete-1", "Diabète de type 1", ""),
            ("diabete-2", "Diabète de type 2", ""),
            ("insipide", "Diabète insipide", ""),
            ("juvenile", "Diabète juvénile", "Diabète de type I"),
            // « j'ai » ne doit pas amener « ai-je ».
            ("exercice", "De combien d'exercice ai-je besoin ?", ""),
        ];
        let autres: Vec<String> = (0..8).map(|i| format!("autre-{i}")).collect();
        for a in &autres {
            fiches.push((a, "Sujet voisin", "suivi du diabète ; dosage du sucre"));
        }
        let c = base_de_test(&fiches);
        assert_eq!(cles_dans(&c, "J'ai du diabète, c'est quoi ?"), ["diabete"]);
        assert_eq!(cles_dans(&c, "DIABETES"), ["diabete"]);
        // La fiche la plus precise d'abord ; « type 1 » et « type I » ne sont pas nommes par
        // « type 2 ».
        assert_eq!(cles_dans(&c, "diabète de type 2"), ["diabete-2", "diabete"]);
        // Un mot frequent qui ne nomme aucun titre en entier n'amene toujours rien.
        assert!(cles_dans(&c, "que veut dire mon dosage ?").is_empty());
    }

    #[test]
    fn des_nombres_seuls_ne_nomment_rien() {
        // « ca » est un mot vide : le nom « CA 19-9 » se reduit a « 19 9 », que les valeurs de
        // la personne ne doivent pas donner.
        let c = base_de_test(&[("ca", "Taux de marqueur", "CA 19-9")]);
        assert!(cles_dans(&c, "mon taux est a 19,9").is_empty());
    }

    #[test]
    fn la_ligature_oe_ne_compte_pas() {
        let c = base_de_test(&[("coeur", "Maladies du cœur", ""), ("oedeme", "Œdème", "")]);
        assert_eq!(cles_dans(&c, "une maladie du coeur"), ["coeur"]);
        assert_eq!(cles_dans(&c, "maladies du cœur"), ["coeur"]);
        assert_eq!(cles_dans(&c, "oedeme"), ["oedeme"]);
    }

    /// Banc du 2026-12-09 sur la base complete : un mot rare de la question amenait une fiche
    /// qu'elle ne nommait pas.
    #[test]
    fn un_mot_seul_ne_nomme_pas_un_nom_plus_long() {
        let c = base_de_test(&[
            ("utero", "Exposition in utero", ""),
            ("dos", "Mal de dos", ""),
            ("genou", "Genoux", ""),
            ("ait", "Accident ischémique transitoire", "AIT"),
        ]);
        assert!(cles_dans(&c, "what is in my blood").is_empty());
        assert!(cles_dans(&c, "j'ai mal au ventre").is_empty());
        assert_eq!(cles_dans(&c, "j'ai mal au dos"), ["dos"]);
        // Pluriel en x : l'index garde « genoux », la question dit « genou ».
        assert_eq!(cles_dans(&c, "mon genou"), ["genou"]);
        // « ait » est une forme d'avoir, pas l'accident ischemique transitoire.
        // ⚠️ Prix connu : le sigle « AIT » ne nomme plus la fiche, son nom en entier si.
        assert!(cles_dans(&c, "qu'il ait de la fievre").is_empty());
        assert_eq!(cles_dans(&c, "un accident ischémique transitoire"), ["ait"]);
    }

    #[test]
    fn une_lettre_seule_compte_liee_au_mot_d_avant() {
        let c = base_de_test(&[
            ("vit-a", "Vitamine A", ""),
            ("vit-c", "Vitamine C", ""),
            ("heroine", "Héroïne", "H"),
            ("tropo", "Troponine", "troponine I"),
        ]);
        assert_eq!(cles_dans(&c, "c'est quoi la vitamine A ?"), ["vit-a"]);
        assert_eq!(cles_dans(&c, "vitamine c"), ["vit-c"]);
        // Ni la vitamine sans lettre, ni une lettre ailleurs dans la phrase.
        assert!(cles_dans(&c, "quelle vitamine prendre").is_empty());
        assert!(cles_dans(&c, "c a vitamine").is_empty());
        // Un nom fait d'une lettre seule ne se nomme pas.
        assert!(cles_dans(&c, "prise a 8 h").is_empty());
        assert_eq!(cles_dans(&c, "ma troponine i"), ["tropo"]);
    }

    /// Fiches trouvees dans une base complete (`SAUGE_BASE`) pour quelques questions.
    #[test]
    #[ignore]
    fn base_complete() {
        let Ok(chemin) = std::env::var("SAUGE_BASE") else {
            return;
        };
        let c = Connection::open(chemin).unwrap();
        for q in [
            "diabète",
            "j'ai du diabète de type 2",
            "j'ai fait une prise de sang, que veut dire mon dosage ?",
            "crise cardiaque",
            "cancer du sein",
            "œdème des jambes",
            "maladie du coeur",
            "grossesse",
            "mal de dos",
            "que veut dire NFS sur mon analyse ?",
            "c'est quoi la TSH",
            "cholestérol",
            "douleur",
            "quel temps fera-t-il demain",
        ] {
            println!(
                "{q} : {:?}",
                chercher_dans(&c, q)
                    .into_iter()
                    .map(|f| f.titre)
                    .collect::<Vec<_>>()
            );
        }
    }

    fn fiche(cle: &str, longueur: usize) -> Fiche {
        Fiche {
            cle: cle.into(),
            citation: String::new(),
            titre: String::new(),
            url: String::new(),
            mise_a_jour: String::new(),
            texte: "x".repeat(longueur),
        }
    }

    #[test]
    fn les_fiches_envoyees_tiennent_dans_le_budget() {
        let m = FICHES_CARACTERES_MAX;
        let garde = |l: Vec<Fiche>| -> Vec<String> {
            dans_le_budget(l).into_iter().map(|f| f.cle).collect()
        };
        // La deuxieme ne tient plus, la troisieme si.
        assert_eq!(
            garde(vec![fiche("a", m - 100), fiche("b", 200), fiche("c", 100)]),
            ["a", "c"]
        );
        assert_eq!(garde(vec![fiche("a", m), fiche("b", 1)]), ["a"]);
        // Aucune fiche du socle ne depasse le budget a elle seule.
        let plus_longue: i64 = socle()
            .c
            .query_row("SELECT max(length(texte)) FROM fiches", [], |r| r.get(0))
            .unwrap();
        assert!(plus_longue as usize <= m, "{plus_longue}");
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
            let trouvees: Vec<String> = chercher(v["question"].as_str().unwrap())
                .into_iter()
                .map(|f| f.cle)
                .collect();
            println!("{} : {trouvees:?}", v["id"]);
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

    #[test]
    fn les_unites_d_un_texte() {
        assert_eq!(
            unites("LDL 2.01 G/L, glycémie 5,8 mmol/L ; TSH 2 mUI/L ; 12 µmol/l et 150 mg/dL"),
            ["g/l", "mmol/l", "mui/l", "umol/l", "mg/dl"]
        );
        // Ni une dose seule, ni un pourcentage, ni un « / » de phrase.
        assert!(unites("500 mg par jour, 5.9 %, et/ou 24 h/24, 2 mg/kg").is_empty());
    }

    #[test]
    fn des_unites_differentes_sont_signalees_sans_conversion() {
        let mut f = fiche("ldl", 0);
        f.texte = "Moins de 100 mg/dL : optimal.".into();
        let a = ecart_d_unites("Mon LDL est a 2.01 G/L, c'est grave ?", &[f.clone()]).unwrap();
        assert!(a.contains("en g/l") && a.contains("en mg/dl"), "{a}");
        assert!(a.contains("ne convertis rien"));
        // Meme unite, ou aucune unite dans la question : rien a signaler.
        assert!(ecart_d_unites("Mon LDL est a 160 mg/dl", &[f.clone()]).is_none());
        assert!(ecart_d_unites("c'est quoi le LDL ?", &[f]).is_none());
    }
}
