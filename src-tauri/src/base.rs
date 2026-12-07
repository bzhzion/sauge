//! Base du foyer : un fichier SQLite dans le dossier de donnees LOCAL (`chemins::base()`).
//!
//! ⛔ **Tout ce qui est ici est saisi ou valide par l'utilisateur.** Le modele propose (valeurs
//! lues sur une analyse, questions reformulees), l'utilisateur confirme, et seule la version
//! confirmee entre en base. Aucune colonne ne porte une interpretation produite par le modele,
//! a l'exception du resume d'un document, qui renvoie toujours au document source.
//!
//! Schema idempotent (`IF NOT EXISTS`), version dans `PRAGMA user_version`.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const VERSION_SCHEMA: i32 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS personnes (
  id INTEGER PRIMARY KEY,
  nom TEXT NOT NULL,
  naissance TEXT,
  allergies TEXT NOT NULL DEFAULT '',
  traitements TEXT NOT NULL DEFAULT '',
  antecedents TEXT NOT NULL DEFAULT '',
  vaccins TEXT NOT NULL DEFAULT '',
  consentement TEXT NOT NULL,
  cree_le INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS documents (
  id INTEGER PRIMARY KEY,
  personne_id INTEGER NOT NULL REFERENCES personnes(id) ON DELETE CASCADE,
  titre TEXT NOT NULL,
  genre TEXT NOT NULL,
  date_doc TEXT,
  fichier TEXT NOT NULL,
  nom_origine TEXT NOT NULL,
  texte TEXT,
  resume TEXT,
  ajoute_le INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS valeurs (
  id INTEGER PRIMARY KEY,
  personne_id INTEGER NOT NULL REFERENCES personnes(id) ON DELETE CASCADE,
  document_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
  code TEXT NOT NULL,
  libelle TEXT NOT NULL,
  valeur REAL NOT NULL,
  unite TEXT NOT NULL,
  ref_basse REAL,
  ref_haute REAL,
  date TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS valeurs_personne_code ON valeurs(personne_id, code, date);
CREATE TABLE IF NOT EXISTS symptomes (
  id INTEGER PRIMARY KEY,
  personne_id INTEGER NOT NULL REFERENCES personnes(id) ON DELETE CASCADE,
  date TEXT NOT NULL,
  description TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS rappels (
  id INTEGER PRIMARY KEY,
  personne_id INTEGER NOT NULL REFERENCES personnes(id) ON DELETE CASCADE,
  titre TEXT NOT NULL,
  date TEXT NOT NULL,
  genre TEXT NOT NULL,
  fait INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS questions (
  id INTEGER PRIMARY KEY,
  personne_id INTEGER NOT NULL REFERENCES personnes(id) ON DELETE CASCADE,
  texte TEXT NOT NULL,
  posee INTEGER NOT NULL DEFAULT 0,
  cree_le INTEGER NOT NULL
);
";

pub fn maintenant() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn e(err: rusqlite::Error) -> String {
    format!("Base du foyer : {err}")
}

pub fn ouvrir(chemin: &Path) -> Result<Connection, String> {
    if let Some(dossier) = chemin.parent() {
        std::fs::create_dir_all(dossier).map_err(|err| format!("Dossier de donnees : {err}"))?;
    }
    let c = Connection::open(chemin).map_err(e)?;
    c.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
        .map_err(e)?;
    c.execute_batch(SCHEMA).map_err(e)?;
    let version: i32 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(e)?;
    if version < VERSION_SCHEMA {
        c.execute_batch(&format!("PRAGMA user_version = {VERSION_SCHEMA}"))
            .map_err(e)?;
    }
    Ok(c)
}

/// Dates saisies : `AAAA-MM-JJ`, rien d'autre. Refuser plutot que ranger une date ambigue,
/// qui fausserait l'ordre des courbes sans rien signaler.
pub fn date_valide(d: &str) -> bool {
    let o = d.as_bytes();
    o.len() == 10
        && o[4] == b'-'
        && o[7] == b'-'
        && o.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&d[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&d[8..10].parse::<u8>().unwrap_or(0))
}

fn exiger_date(d: &str) -> Result<(), String> {
    if date_valide(d) {
        Ok(())
    } else {
        Err(format!("Date invalide : « {d} » (attendu AAAA-MM-JJ)."))
    }
}

fn texte_borne(t: &str, nom: &str, max: usize) -> Result<(), String> {
    if t.chars().count() > max {
        Err(format!("{nom} : {max} caracteres au plus."))
    } else {
        Ok(())
    }
}

// ── Personnes ────────────────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
pub struct Personne {
    pub id: i64,
    pub nom: String,
    pub naissance: Option<String>,
    pub allergies: String,
    pub traitements: String,
    pub antecedents: String,
    pub vaccins: String,
    /// `personne` (la personne elle-meme) ou `representant` (parent ou tuteur d'un mineur ou
    /// d'un majeur protege). Exige a la creation : conditions HAI-DEF, suivi avec consentement.
    pub consentement: String,
}

fn verifier_personne(p: &Personne) -> Result<(), String> {
    if p.nom.trim().is_empty() {
        return Err("Le nom est obligatoire.".into());
    }
    texte_borne(&p.nom, "Nom", 100)?;
    for (t, n) in [
        (&p.allergies, "Allergies"),
        (&p.traitements, "Traitements"),
        (&p.antecedents, "Antecedents"),
        (&p.vaccins, "Vaccins"),
    ] {
        texte_borne(t, n, 5000)?;
    }
    if let Some(d) = &p.naissance {
        exiger_date(d)?;
    }
    if p.consentement != "personne" && p.consentement != "representant" {
        return Err("Le consentement doit etre indique.".into());
    }
    Ok(())
}

pub fn personnes(c: &Connection) -> Result<Vec<Personne>, String> {
    let mut s = c
        .prepare("SELECT id, nom, naissance, allergies, traitements, antecedents, vaccins, consentement FROM personnes ORDER BY nom COLLATE NOCASE")
        .map_err(e)?;
    let lignes = s
        .query_map([], |r| {
            Ok(Personne {
                id: r.get(0)?,
                nom: r.get(1)?,
                naissance: r.get(2)?,
                allergies: r.get(3)?,
                traitements: r.get(4)?,
                antecedents: r.get(5)?,
                vaccins: r.get(6)?,
                consentement: r.get(7)?,
            })
        })
        .map_err(e)?;
    lignes.collect::<Result<_, _>>().map_err(e)
}

#[cfg(test)]
pub fn personne(c: &Connection, id: i64) -> Result<Personne, String> {
    personnes(c)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "Personne introuvable.".into())
}

pub fn enregistrer_personne(c: &Connection, p: &Personne) -> Result<i64, String> {
    verifier_personne(p)?;
    if p.id == 0 {
        c.execute(
            "INSERT INTO personnes (nom, naissance, allergies, traitements, antecedents, vaccins, consentement, cree_le) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![p.nom.trim(), p.naissance, p.allergies, p.traitements, p.antecedents, p.vaccins, p.consentement, maintenant()],
        )
        .map_err(e)?;
        Ok(c.last_insert_rowid())
    } else {
        let n = c
            .execute(
                "UPDATE personnes SET nom=?2, naissance=?3, allergies=?4, traitements=?5, antecedents=?6, vaccins=?7, consentement=?8 WHERE id=?1",
                params![p.id, p.nom.trim(), p.naissance, p.allergies, p.traitements, p.antecedents, p.vaccins, p.consentement],
            )
            .map_err(e)?;
        if n == 1 {
            Ok(p.id)
        } else {
            Err("Personne introuvable.".into())
        }
    }
}

// ── Documents ────────────────────────────────────────────────────────────────────────────

pub const GENRES_DOCUMENT: [&str; 5] =
    ["analyse", "ordonnance", "compte_rendu", "imagerie", "autre"];

#[derive(Serialize, Clone)]
pub struct Document {
    pub id: i64,
    pub personne_id: i64,
    pub titre: String,
    pub genre: String,
    pub date_doc: Option<String>,
    pub fichier: String,
    pub nom_origine: String,
    pub a_du_texte: bool,
    pub resume: Option<String>,
}

pub struct NouveauDocument<'a> {
    pub personne_id: i64,
    pub titre: &'a str,
    pub genre: &'a str,
    pub date_doc: Option<&'a str>,
    pub fichier: &'a str,
    pub nom_origine: &'a str,
    pub texte: Option<&'a str>,
}

pub fn ajouter_document(c: &Connection, d: &NouveauDocument) -> Result<i64, String> {
    if d.titre.trim().is_empty() {
        return Err("Le titre est obligatoire.".into());
    }
    texte_borne(d.titre, "Titre", 200)?;
    if !GENRES_DOCUMENT.contains(&d.genre) {
        return Err("Type de document inconnu.".into());
    }
    if let Some(date) = d.date_doc {
        exiger_date(date)?;
    }
    c.execute(
        "INSERT INTO documents (personne_id, titre, genre, date_doc, fichier, nom_origine, texte, ajoute_le) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![d.personne_id, d.titre.trim(), d.genre, d.date_doc, d.fichier, d.nom_origine, d.texte, maintenant()],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

fn ligne_document(r: &rusqlite::Row) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        personne_id: r.get(1)?,
        titre: r.get(2)?,
        genre: r.get(3)?,
        date_doc: r.get(4)?,
        fichier: r.get(5)?,
        nom_origine: r.get(6)?,
        a_du_texte: r
            .get::<_, Option<String>>(7)?
            .is_some_and(|t| !t.trim().is_empty()),
        resume: r.get(8)?,
    })
}

const COLONNES_DOCUMENT: &str =
    "id, personne_id, titre, genre, date_doc, fichier, nom_origine, texte, resume";

pub fn documents(c: &Connection, personne_id: i64) -> Result<Vec<Document>, String> {
    let mut s = c
        .prepare(&format!("SELECT {COLONNES_DOCUMENT} FROM documents WHERE personne_id=?1 ORDER BY COALESCE(date_doc, '') DESC, id DESC"))
        .map_err(e)?;
    let l = s.query_map([personne_id], ligne_document).map_err(e)?;
    l.collect::<Result<_, _>>().map_err(e)
}

pub fn document(c: &Connection, id: i64) -> Result<Document, String> {
    c.query_row(
        &format!("SELECT {COLONNES_DOCUMENT} FROM documents WHERE id=?1"),
        [id],
        ligne_document,
    )
    .optional()
    .map_err(e)?
    .ok_or_else(|| "Document introuvable.".into())
}

pub fn texte_document(c: &Connection, id: i64) -> Result<Option<String>, String> {
    c.query_row("SELECT texte FROM documents WHERE id=?1", [id], |r| {
        r.get(0)
    })
    .map_err(e)
}

pub fn enregistrer_resume(c: &Connection, id: i64, resume: &str) -> Result<(), String> {
    c.execute(
        "UPDATE documents SET resume=?2 WHERE id=?1",
        params![id, resume],
    )
    .map_err(e)?;
    Ok(())
}

/// Rend le nom du fichier a supprimer du disque.
pub fn supprimer_document(c: &Connection, id: i64) -> Result<String, String> {
    let d = document(c, id)?;
    c.execute("DELETE FROM documents WHERE id=?1", [id])
        .map_err(e)?;
    Ok(d.fichier)
}

/// Tous les fichiers d'une personne, pour les supprimer du disque avec elle.
pub fn supprimer_personne(c: &Connection, id: i64) -> Result<Vec<String>, String> {
    let fichiers = documents(c, id)?.into_iter().map(|d| d.fichier).collect();
    c.execute("DELETE FROM personnes WHERE id=?1", [id])
        .map_err(e)?;
    Ok(fichiers)
}

// ── Valeurs d'analyses ───────────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
pub struct Valeur {
    #[serde(default)]
    pub id: i64,
    pub code: String,
    pub libelle: String,
    pub valeur: f64,
    pub unite: String,
    pub ref_basse: Option<f64>,
    pub ref_haute: Option<f64>,
    pub date: String,
    #[serde(default)]
    pub document_id: Option<i64>,
}

pub fn enregistrer_valeurs(
    c: &mut Connection,
    personne_id: i64,
    valeurs: &[Valeur],
) -> Result<usize, String> {
    for v in valeurs {
        exiger_date(&v.date)?;
        if v.code.trim().is_empty() || v.libelle.trim().is_empty() {
            return Err("Chaque valeur doit avoir un nom.".into());
        }
        if !v.valeur.is_finite() {
            return Err(format!("Valeur illisible pour {}.", v.libelle));
        }
    }
    // Une transaction : tout le lot validé entre, ou rien.
    let t = c.transaction().map_err(e)?;
    for v in valeurs {
        t.execute(
            "INSERT INTO valeurs (personne_id, document_id, code, libelle, valeur, unite, ref_basse, ref_haute, date) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![personne_id, v.document_id, v.code, v.libelle.trim(), v.valeur, v.unite.trim(), v.ref_basse, v.ref_haute, v.date],
        )
        .map_err(e)?;
    }
    t.commit().map_err(e)?;
    Ok(valeurs.len())
}

pub fn valeurs(c: &Connection, personne_id: i64) -> Result<Vec<Valeur>, String> {
    let mut s = c
        .prepare("SELECT id, code, libelle, valeur, unite, ref_basse, ref_haute, date, document_id FROM valeurs WHERE personne_id=?1 ORDER BY code, date")
        .map_err(e)?;
    let l = s
        .query_map([personne_id], |r| {
            Ok(Valeur {
                id: r.get(0)?,
                code: r.get(1)?,
                libelle: r.get(2)?,
                valeur: r.get(3)?,
                unite: r.get(4)?,
                ref_basse: r.get(5)?,
                ref_haute: r.get(6)?,
                date: r.get(7)?,
                document_id: r.get(8)?,
            })
        })
        .map_err(e)?;
    l.collect::<Result<_, _>>().map_err(e)
}

pub fn supprimer_valeur(c: &Connection, id: i64) -> Result<(), String> {
    c.execute("DELETE FROM valeurs WHERE id=?1", [id])
        .map_err(e)?;
    Ok(())
}

// ── Journal, rappels, questions ──────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
pub struct Symptome {
    #[serde(default)]
    pub id: i64,
    pub date: String,
    pub description: String,
}

pub fn ajouter_symptome(c: &Connection, personne_id: i64, s: &Symptome) -> Result<i64, String> {
    exiger_date(&s.date)?;
    if s.description.trim().is_empty() {
        return Err("La description est vide.".into());
    }
    texte_borne(&s.description, "Description", 5000)?;
    c.execute(
        "INSERT INTO symptomes (personne_id, date, description) VALUES (?1, ?2, ?3)",
        params![personne_id, s.date, s.description.trim()],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

pub fn symptomes(c: &Connection, personne_id: i64) -> Result<Vec<Symptome>, String> {
    let mut s = c
        .prepare("SELECT id, date, description FROM symptomes WHERE personne_id=?1 ORDER BY date DESC, id DESC")
        .map_err(e)?;
    let l = s
        .query_map([personne_id], |r| {
            Ok(Symptome {
                id: r.get(0)?,
                date: r.get(1)?,
                description: r.get(2)?,
            })
        })
        .map_err(e)?;
    l.collect::<Result<_, _>>().map_err(e)
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Rappel {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub personne_id: i64,
    pub titre: String,
    pub date: String,
    /// `rendez_vous`, `ordonnance` (renouvellement) ou `vaccin`. Aucun rappel de prise ni de
    /// dose : ce serait de l'aide au traitement.
    pub genre: String,
    #[serde(default)]
    pub fait: bool,
}

pub fn ajouter_rappel(c: &Connection, personne_id: i64, r: &Rappel) -> Result<i64, String> {
    exiger_date(&r.date)?;
    if r.titre.trim().is_empty() {
        return Err("Le titre est vide.".into());
    }
    texte_borne(&r.titre, "Titre", 200)?;
    if !["rendez_vous", "ordonnance", "vaccin"].contains(&r.genre.as_str()) {
        return Err("Type de rappel inconnu.".into());
    }
    c.execute(
        "INSERT INTO rappels (personne_id, titre, date, genre) VALUES (?1, ?2, ?3, ?4)",
        params![personne_id, r.titre.trim(), r.date, r.genre],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

/// `personne_id` nul : les rappels de tout le foyer (page d'accueil).
pub fn rappels(c: &Connection, personne_id: Option<i64>) -> Result<Vec<Rappel>, String> {
    let mut s = c
        .prepare("SELECT id, personne_id, titre, date, genre, fait FROM rappels WHERE (?1 IS NULL OR personne_id=?1) ORDER BY fait, date")
        .map_err(e)?;
    let l = s
        .query_map([personne_id], |r| {
            Ok(Rappel {
                id: r.get(0)?,
                personne_id: r.get(1)?,
                titre: r.get(2)?,
                date: r.get(3)?,
                genre: r.get(4)?,
                fait: r.get::<_, i64>(5)? != 0,
            })
        })
        .map_err(e)?;
    l.collect::<Result<_, _>>().map_err(e)
}

pub fn marquer_rappel(c: &Connection, id: i64, fait: bool) -> Result<(), String> {
    c.execute(
        "UPDATE rappels SET fait=?2 WHERE id=?1",
        params![id, fait as i64],
    )
    .map_err(e)?;
    Ok(())
}

#[derive(Serialize, Clone)]
pub struct Question {
    pub id: i64,
    pub texte: String,
    pub posee: bool,
}

pub fn ajouter_question(c: &Connection, personne_id: i64, texte: &str) -> Result<i64, String> {
    if texte.trim().is_empty() {
        return Err("La question est vide.".into());
    }
    texte_borne(texte, "Question", 1000)?;
    c.execute(
        "INSERT INTO questions (personne_id, texte, cree_le) VALUES (?1, ?2, ?3)",
        params![personne_id, texte.trim(), maintenant()],
    )
    .map_err(e)?;
    Ok(c.last_insert_rowid())
}

pub fn questions(c: &Connection, personne_id: i64) -> Result<Vec<Question>, String> {
    let mut s = c
        .prepare("SELECT id, texte, posee FROM questions WHERE personne_id=?1 ORDER BY posee, id")
        .map_err(e)?;
    let l = s
        .query_map([personne_id], |r| {
            Ok(Question {
                id: r.get(0)?,
                texte: r.get(1)?,
                posee: r.get::<_, i64>(2)? != 0,
            })
        })
        .map_err(e)?;
    l.collect::<Result<_, _>>().map_err(e)
}

pub fn marquer_question(c: &Connection, id: i64, posee: bool) -> Result<(), String> {
    c.execute(
        "UPDATE questions SET posee=?2 WHERE id=?1",
        params![id, posee as i64],
    )
    .map_err(e)?;
    Ok(())
}

/// Suppression generique des petites lignes (journal, rappels, questions).
pub fn supprimer(c: &Connection, table: &str, id: i64) -> Result<(), String> {
    // ⛔ Liste fermee : le nom de table ne vient jamais tel quel de l'interface.
    let table = match table {
        "symptomes" => "symptomes",
        "rappels" => "rappels",
        "questions" => "questions",
        _ => return Err("Suppression refusee.".into()),
    };
    c.execute(&format!("DELETE FROM {table} WHERE id=?1"), [id])
        .map_err(e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Connection {
        ouvrir(Path::new(":memory:")).unwrap()
    }

    fn alice(c: &Connection) -> i64 {
        enregistrer_personne(
            c,
            &Personne {
                id: 0,
                nom: "Alice".into(),
                naissance: Some("2015-03-02".into()),
                allergies: String::new(),
                traitements: String::new(),
                antecedents: String::new(),
                vaccins: String::new(),
                consentement: "representant".into(),
            },
        )
        .unwrap()
    }

    #[test]
    fn le_schema_se_rejoue_sans_erreur() {
        let c = base();
        c.execute_batch(SCHEMA).unwrap();
    }

    #[test]
    fn une_personne_sans_consentement_est_refusee() {
        let c = base();
        let mut p = personne(&c, alice(&c)).unwrap();
        p.id = 0;
        p.consentement = String::new();
        assert!(enregistrer_personne(&c, &p).is_err());
    }

    #[test]
    fn les_dates_ambigues_sont_refusees() {
        assert!(date_valide("2026-12-07"));
        assert!(!date_valide("07/12/2026"));
        assert!(!date_valide("2026-13-01"));
        assert!(!date_valide("2026-1-1"));
    }

    #[test]
    fn supprimer_une_personne_supprime_ses_donnees() {
        let mut c = base();
        let id = alice(&c);
        enregistrer_valeurs(
            &mut c,
            id,
            &[Valeur {
                id: 0,
                code: "hba1c".into(),
                libelle: "HbA1c".into(),
                valeur: 5.4,
                unite: "%".into(),
                ref_basse: Some(4.0),
                ref_haute: Some(6.0),
                date: "2026-11-02".into(),
                document_id: None,
            }],
        )
        .unwrap();
        supprimer_personne(&c, id).unwrap();
        assert!(valeurs(&c, id).unwrap().is_empty());
    }

    #[test]
    fn la_suppression_generique_refuse_une_table_inconnue() {
        let c = base();
        assert!(supprimer(&c, "personnes", 1).is_err());
    }
}
