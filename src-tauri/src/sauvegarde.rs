//! Sauvegarde chiffree du foyer : la base et les documents dans une archive zip, chiffree par
//! age avec une phrase de passe (scrypt). Fichier `.sauge`, que l'utilisateur range ou il veut.
//!
//! ⛔ **Sans la phrase de passe, la sauvegarde est perdue** : Sauge ne la garde nulle part et
//! ne peut pas la retrouver. C'est voulu, et l'interface le dit.
//! ⛔ **La restauration ne detruit rien** : l'etat courant est mis de cote
//! (`*.avant-restauration`) avant d'etre remplace.

use age::secrecy::SecretString;
use rusqlite::Connection;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::{base, chemins, documents};

const BASE: &str = "foyer.sqlite";
/// 12 caracteres : la sauvegarde peut sortir du foyer (cle USB, nuage), la phrase de passe est
/// la seule protection des donnees de sante qu'elle contient.
pub const LONGUEUR_MIN: usize = 12;

pub fn chemin_base() -> Result<PathBuf, String> {
    Ok(chemins::base()?.join(BASE))
}

fn verifier_phrase(p: &str) -> Result<(), String> {
    if p.chars().count() < LONGUEUR_MIN {
        Err(format!(
            "Phrase de passe trop courte ({LONGUEUR_MIN} caracteres au moins)."
        ))
    } else {
        Ok(())
    }
}

/// Ecrit la sauvegarde dans `destination`. Rend le nombre de documents inclus.
pub fn exporter(c: &Connection, destination: &Path, phrase: &str) -> Result<usize, String> {
    verifier_phrase(phrase)?;
    let travail = chemins::base()?.join("sauvegarde.tmp");
    let _ = fs::remove_dir_all(&travail);
    fs::create_dir_all(&travail).map_err(|e| format!("Sauvegarde : {e}"))?;
    let resultat = (|| {
        // Copie coherente de la base, meme pendant son utilisation.
        let copie = travail.join(BASE);
        c.execute("VACUUM INTO ?1", [copie.to_string_lossy()])
            .map_err(|e| format!("Copie de la base : {e}"))?;

        let archive = travail.join("archive.zip");
        let mut zip = zip::ZipWriter::new(BufWriter::new(
            File::create(&archive).map_err(|e| format!("Archive : {e}"))?,
        ));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut ajouter = |nom: &str, chemin: &Path| -> Result<(), String> {
            zip.start_file(nom, options)
                .map_err(|e| format!("Archive : {e}"))?;
            let mut f = File::open(chemin).map_err(|e| format!("Archive : {e}"))?;
            io::copy(&mut f, &mut zip).map_err(|e| format!("Archive : {e}"))?;
            Ok(())
        };
        ajouter(BASE, &copie)?;
        let mut n = 0;
        let dossier = documents::dossier()?;
        if dossier.is_dir() {
            for entree in fs::read_dir(&dossier).map_err(|e| format!("Documents : {e}"))? {
                let entree = entree.map_err(|e| format!("Documents : {e}"))?;
                if entree.path().is_file() {
                    let nom = entree.file_name().to_string_lossy().into_owned();
                    ajouter(&format!("documents/{nom}"), &entree.path())?;
                    n += 1;
                }
            }
        }
        zip.finish().map_err(|e| format!("Archive : {e}"))?;

        // Chiffrement en flux : l'archive peut faire des centaines de Mo.
        let partiel = destination.with_extension("sauge.partiel");
        {
            let sortie = BufWriter::new(
                File::create(&partiel).map_err(|e| format!("Fichier de sauvegarde : {e}"))?,
            );
            let chiffreur =
                age::Encryptor::with_user_passphrase(SecretString::from(phrase.to_string()));
            let mut ecrivain = chiffreur
                .wrap_output(sortie)
                .map_err(|e| format!("Chiffrement : {e}"))?;
            let mut entree =
                BufReader::new(File::open(&archive).map_err(|e| format!("Archive : {e}"))?);
            io::copy(&mut entree, &mut ecrivain).map_err(|e| format!("Chiffrement : {e}"))?;
            ecrivain
                .finish()
                .and_then(|mut w| w.flush())
                .map_err(|e| format!("Chiffrement : {e}"))?;
        }
        // Relire avant d'annoncer le succes : une sauvegarde qui ne se dechiffre pas ne vaut
        // rien, et on ne le decouvrirait que le jour ou on en a besoin.
        let verification = travail.join("verification");
        dechiffrer_vers(&partiel, phrase, &verification)?;
        fs::rename(&partiel, destination).map_err(|e| format!("Fichier de sauvegarde : {e}"))?;
        Ok(n)
    })();
    let _ = fs::remove_dir_all(&travail);
    resultat
}

/// Dechiffre et decompresse dans `dossier`, puis verifie que la base s'ouvre.
fn dechiffrer_vers(fichier: &Path, phrase: &str, dossier: &Path) -> Result<(), String> {
    let entree = BufReader::new(File::open(fichier).map_err(|e| format!("Sauvegarde : {e}"))?);
    let dechiffreur =
        age::Decryptor::new(entree).map_err(|_| "Ce fichier n'est pas une sauvegarde Sauge.")?;
    let identite = age::scrypt::Identity::new(SecretString::from(phrase.to_string()));
    let mut lecteur = dechiffreur
        .decrypt(std::iter::once(&identite as &dyn age::Identity))
        .map_err(|_| "Phrase de passe incorrecte, ou fichier abime.")?;
    let mut clair = Vec::new();
    lecteur
        .read_to_end(&mut clair)
        .map_err(|e| format!("Dechiffrement : {e}"))?;

    let _ = fs::remove_dir_all(dossier);
    fs::create_dir_all(dossier.join("documents")).map_err(|e| format!("Restauration : {e}"))?;
    let mut zip = zip::ZipArchive::new(io::Cursor::new(clair))
        .map_err(|e| format!("Archive illisible : {e}"))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| format!("Archive : {e}"))?;
        let nom = f.name().to_string();
        // ⛔ Liste fermee de noms : une archive forgee ne doit rien ecrire hors du dossier.
        let cible = if nom == BASE {
            dossier.join(BASE)
        } else if let Some(doc) = nom.strip_prefix("documents/") {
            documents::chemin(doc)?;
            dossier.join("documents").join(doc)
        } else {
            return Err(format!("Contenu inattendu dans la sauvegarde : {nom}"));
        };
        let mut sortie = File::create(&cible).map_err(|e| format!("Restauration : {e}"))?;
        io::copy(&mut f, &mut sortie).map_err(|e| format!("Restauration : {e}"))?;
    }
    let restauree = dossier.join(BASE);
    if !restauree.is_file() {
        return Err("La sauvegarde ne contient pas de base.".into());
    }
    let c = base::ouvrir(&restauree)?;
    base::personnes(&c)?;
    Ok(())
}

/// Remplace la base et les documents par ceux de la sauvegarde. L'appelant doit avoir FERME
/// sa connexion a la base, et en rouvrir une ensuite.
pub fn restaurer(fichier: &Path, phrase: &str) -> Result<(), String> {
    let racine = chemins::base()?;
    let travail = racine.join("restauration.tmp");
    dechiffrer_vers(fichier, phrase, &travail)?;

    let base_courante = chemin_base()?;
    let docs_courants = documents::dossier()?;
    let base_avant = racine.join("foyer.sqlite.avant-restauration");
    let docs_avant = racine.join("documents.avant-restauration");
    let _ = fs::remove_file(&base_avant);
    let _ = fs::remove_dir_all(&docs_avant);
    for annexe in ["-wal", "-shm"] {
        let _ = fs::remove_file(racine.join(format!("{BASE}{annexe}")));
    }
    if base_courante.exists() {
        fs::rename(&base_courante, &base_avant).map_err(|e| format!("Mise de cote : {e}"))?;
    }
    if docs_courants.exists() {
        fs::rename(&docs_courants, &docs_avant).map_err(|e| format!("Mise de cote : {e}"))?;
    }
    fs::rename(travail.join(BASE), &base_courante).map_err(|e| format!("Restauration : {e}"))?;
    fs::rename(travail.join("documents"), &docs_courants)
        .map_err(|e| format!("Restauration : {e}"))?;
    let _ = fs::remove_dir_all(&travail);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Aller-retour complet dans un dossier jetable : exporter, abimer, restaurer, relire.
    /// Le seul test qui pose `SAUGE_DONNEES` : les autres ne touchent pas au dossier de donnees.
    #[test]
    fn une_sauvegarde_se_restaure_a_l_identique() {
        let dossier = std::env::temp_dir().join(format!("sauge-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        // SAFETY: seul test du binaire a lire ou ecrire cette variable.
        unsafe { std::env::set_var("SAUGE_DONNEES", &dossier) };

        let c = base::ouvrir(&chemin_base().unwrap()).unwrap();
        let p = base::Personne {
            id: 0,
            nom: "Alice".into(),
            naissance: None,
            allergies: "Pénicilline".into(),
            traitements: String::new(),
            antecedents: String::new(),
            vaccins: String::new(),
            consentement: "personne".into(),
        };
        let id = base::enregistrer_personne(&c, &p).unwrap();
        fs::create_dir_all(documents::dossier().unwrap()).unwrap();
        fs::write(
            documents::dossier().unwrap().join("abc.pdf"),
            b"%PDF-1.7 essai",
        )
        .unwrap();

        let fichier = dossier.join("foyer.sauge");
        assert!(exporter(&c, &fichier, "court").is_err());
        assert_eq!(
            exporter(&c, &fichier, "une phrase assez longue").unwrap(),
            1
        );

        // On abime l'etat courant, puis on restaure.
        base::supprimer_personne(&c, id).unwrap();
        fs::remove_file(documents::dossier().unwrap().join("abc.pdf")).unwrap();
        drop(c);
        assert!(restaurer(&fichier, "mauvaise phrase de passe").is_err());
        restaurer(&fichier, "une phrase assez longue").unwrap();

        let c = base::ouvrir(&chemin_base().unwrap()).unwrap();
        let ps = base::personnes(&c).unwrap();
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].allergies, "Pénicilline");
        assert!(documents::dossier().unwrap().join("abc.pdf").is_file());
        assert!(dossier.join("foyer.sqlite.avant-restauration").is_file());
        drop(c);
        let _ = fs::remove_dir_all(&dossier);
    }
}
