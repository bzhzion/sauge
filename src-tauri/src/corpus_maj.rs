//! Mise a jour du corpus verifie depuis `dl.breizhzion.com/sauge-corpus/`, publie par le
//! programme `bzhzion/sauge-corpus`.
//!
//! Rien ne part de l'ordinateur sauf la demande des fichiers : ni question, ni donnee de sante,
//! ni identifiant. Et rien ne se fait sans que l'utilisateur l'ait demande.
//!
//! Ordre des controles, du moins couteux au plus couteux, et rien n'est remplace avant le
//! dernier :
//! 1. `latest.json` est signe (Ed25519) par la cle du corpus, dont la moitie publique est ici.
//!    Celui qui peut remplacer un fichier sur le serveur peut remplacer une empreinte a cote ;
//!    il ne peut pas signer sans la cle privee.
//! 2. Format connu, version plus recente que celle en service (jamais de retour en arriere),
//!    contenu different (empreinte).
//! 3. Fichier compresse : taille et SHA-256 annonces. Base decompressee : taille plafonnee
//!    PENDANT la decompression, puis SHA-256.
//! 4. La base s'ouvre, son format, sa version et son empreinte sont ceux du manifeste.

use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use crate::corpus;

const ADRESSE: &str = "https://dl.breizhzion.com/sauge-corpus/";
/// Moitie publique de la cle du corpus (`sauge-corpus/cle-publique.txt`). ⛔ Changer de cle
/// oblige a livrer d'abord un Sauge qui connait la nouvelle.
const CLE_PUBLIQUE: &str = "1nEzFOFvV7Z5wdBy/N+E1tWvIWA7mpVQsWXAmM+FBDs=";
/// Garde-fou contre un manifeste qui annoncerait n'importe quoi (meme signe).
const TAILLE_MAX: u64 = 2 << 30;

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct Manifeste {
    pub format: u32,
    pub version: String,
    pub fiches: u64,
    pub empreinte: String,
    pub fichier: String,
    pub url: String,
    pub taille: u64,
    pub sha256: String,
    pub taille_base: u64,
    pub sha256_base: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .user_agent("Sauge")
        .build()
}

fn lire(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let reponse = agent()
        .get(url)
        .call()
        .map_err(|e| format!("Corpus : {e}"))?;
    let mut octets = Vec::new();
    reponse
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut octets)
        .map_err(|e| format!("Corpus : {e}"))?;
    if octets.len() as u64 > max {
        return Err("Corpus : fichier plus gros qu'annonce.".into());
    }
    Ok(octets)
}

fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Verifie la signature des octets EXACTS de `latest.json`, puis le lit.
pub fn manifeste_signe(latest: &[u8], signature_b64: &str) -> Result<Manifeste, String> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let cle: [u8; 32] = b64
        .decode(CLE_PUBLIQUE)
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or("Cle publique du corpus invalide.")?;
    let cle = VerifyingKey::from_bytes(&cle).map_err(|e| format!("Cle du corpus : {e}"))?;
    let signature: [u8; 64] = b64
        .decode(signature_b64.trim())
        .ok()
        .and_then(|v| v.try_into().ok())
        .ok_or("Signature du corpus illisible.")?;
    cle.verify_strict(latest, &Signature::from_bytes(&signature))
        .map_err(|_| "Signature du corpus invalide : rien n'a ete installe.".to_string())?;
    let m: Manifeste =
        serde_json::from_slice(latest).map_err(|e| format!("Manifeste du corpus : {e}"))?;
    if m.format.to_string() != corpus::FORMAT {
        return Err(
            "Ce corpus demande une version plus recente de Sauge. Mettez Sauge a jour.".into(),
        );
    }
    if !m.url.starts_with(ADRESSE) || m.taille > TAILLE_MAX || m.taille_base > TAILLE_MAX {
        return Err("Manifeste du corpus refuse.".into());
    }
    Ok(m)
}

/// Le manifeste en ligne s'il apporte une version plus recente que celle en service, et
/// d'un autre contenu. `None` : rien a faire.
pub fn verifier() -> Result<Option<Manifeste>, String> {
    let latest = lire(&format!("{ADRESSE}latest.json"), 1 << 16)?;
    let sig = lire(&format!("{ADRESSE}latest.json.sig"), 1 << 10)?;
    let m = manifeste_signe(&latest, &String::from_utf8_lossy(&sig))?;
    Ok(nouveau(&m, &corpus::etat()).then_some(m))
}

fn nouveau(m: &Manifeste, en_service: &corpus::Etat) -> bool {
    m.version > en_service.version
}

/// Decompresse en plafonnant la taille PENDANT la lecture : un fichier hostile ne remplit pas
/// le disque avant d'etre refuse.
fn decompresser(gz: &[u8], sortie: &Path, attendue: u64) -> Result<String, String> {
    let mut lecteur = GzDecoder::new(gz).take(attendue + 1);
    let mut f = File::create(sortie).map_err(|e| format!("Corpus : {e}"))?;
    let mut h = Sha256::new();
    let mut tampon = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = lecteur
            .read(&mut tampon)
            .map_err(|e| format!("Corpus illisible : {e}"))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        h.update(&tampon[..n]);
        f.write_all(&tampon[..n])
            .map_err(|e| format!("Corpus : {e}"))?;
    }
    f.sync_all().map_err(|e| format!("Corpus : {e}"))?;
    if total != attendue {
        return Err(format!("Corpus : {total} octets au lieu de {attendue}."));
    }
    Ok(hex(&h.finalize()))
}

/// Controle une base decompressee contre le manifeste, sans la mettre en service.
fn controler_base(chemin: &Path, m: &Manifeste) -> Result<(), String> {
    let c =
        rusqlite::Connection::open_with_flags(chemin, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Corpus : {e}"))?;
    let (version, fiches) = corpus::lire_meta(&c)?;
    let empreinte: String = c
        .query_row("SELECT valeur FROM meta WHERE cle = 'empreinte'", [], |r| {
            r.get(0)
        })
        .map_err(|e| format!("Corpus : {e}"))?;
    let integrite: String = c
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|e| format!("Corpus : {e}"))?;
    if version != m.version
        || fiches as u64 != m.fiches
        || empreinte != m.empreinte
        || integrite != "ok"
    {
        return Err(
            "Corpus different de ce qu'annonce son manifeste : rien n'a ete installe.".into(),
        );
    }
    Ok(())
}

/// Telecharge, controle et met en service la version du manifeste. En cas d'echec, la base en
/// service reste celle d'avant.
pub fn installer(m: &Manifeste) -> Result<corpus::Etat, String> {
    let destination = corpus::chemin_telecharge()?;
    let dossier = destination
        .parent()
        .ok_or("Dossier du corpus")?
        .to_path_buf();
    fs::create_dir_all(&dossier).map_err(|e| format!("Dossier du corpus : {e}"))?;

    let gz = lire(&m.url, m.taille)?;
    if gz.len() as u64 != m.taille || hex(&Sha256::digest(&gz)) != m.sha256 {
        return Err(
            "Corpus telecharge altere (taille ou empreinte) : rien n'a ete installe.".into(),
        );
    }
    let provisoire = dossier.join("corpus.sqlite.partiel");
    let resultat = decompresser(&gz, &provisoire, m.taille_base).and_then(|empreinte| {
        if empreinte != m.sha256_base {
            return Err("Corpus decompresse altere : rien n'a ete installe.".into());
        }
        controler_base(&provisoire, m)
    });
    if let Err(e) = resultat {
        fs::remove_file(&provisoire).ok();
        return Err(e);
    }
    // La base en service tient le fichier ouvert : la fermer avant de le remplacer.
    corpus::fermer();
    fs::rename(&provisoire, &destination).map_err(|e| {
        fs::remove_file(&provisoire).ok();
        format!("Installation du corpus : {e}")
    })?;
    Ok(corpus::etat())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATEST: &[u8] = br#"{"format": 1}"#;

    #[test]
    fn une_signature_fausse_est_refusee() {
        let b64 = base64::engine::general_purpose::STANDARD;
        let fausse = b64.encode([7u8; 64]);
        assert!(
            manifeste_signe(LATEST, &fausse)
                .unwrap_err()
                .contains("Signature du corpus invalide")
        );
        assert!(manifeste_signe(LATEST, "pas du base64").is_err());
    }

    #[test]
    fn la_cle_publique_est_une_cle_ed25519() {
        let b64 = base64::engine::general_purpose::STANDARD;
        let cle: [u8; 32] = b64.decode(CLE_PUBLIQUE).unwrap().try_into().unwrap();
        VerifyingKey::from_bytes(&cle).unwrap();
    }

    #[test]
    fn jamais_de_retour_en_arriere() {
        let m = |v: &str| Manifeste {
            format: 1,
            version: v.into(),
            fiches: 1,
            empreinte: String::new(),
            fichier: String::new(),
            url: String::new(),
            taille: 0,
            sha256: String::new(),
            taille_base: 0,
            sha256_base: String::new(),
        };
        let e = corpus::Etat {
            version: "2026.12.08.1301".into(),
            fiches: 1,
            telecharge: false,
        };
        assert!(!nouveau(&m("2026.12.08.1259"), &e));
        assert!(!nouveau(&m("2026.12.08.1301"), &e));
        assert!(nouveau(&m("2026.12.09.0700"), &e));
    }

    #[test]
    fn une_decompression_trop_longue_est_arretee() {
        let mut gz = Vec::new();
        {
            let mut enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
            enc.write_all(&vec![0u8; 100_000]).unwrap();
            enc.finish().unwrap();
        }
        let d = std::env::temp_dir().join(format!("sauge-corpus-test-{}", std::process::id()));
        let r = decompresser(&gz, &d, 1_000);
        fs::remove_file(&d).ok();
        assert!(r.unwrap_err().contains("au lieu de 1000"));
    }

    /// Le vrai circuit, contre le serveur : `cargo test -- --ignored corpus_en_ligne`. Installe
    /// dans un dossier jetable (`SAUGE_DONNEES`), jamais dans les donnees du foyer.
    #[test]
    #[ignore]
    fn corpus_en_ligne() {
        let d = std::env::temp_dir().join(format!("sauge-corpus-reel-{}", std::process::id()));
        // SAFETY : test isole, lance seul.
        unsafe { std::env::set_var("SAUGE_DONNEES", &d) };
        let latest = lire(&format!("{ADRESSE}latest.json"), 1 << 16).unwrap();
        let sig = lire(&format!("{ADRESSE}latest.json.sig"), 1 << 10).unwrap();
        let m = manifeste_signe(&latest, &String::from_utf8_lossy(&sig)).unwrap();
        let etat = installer(&m).unwrap();
        println!("{m:?}\n{etat:?}");
        assert_eq!(etat.fiches as u64, m.fiches);
        fs::remove_dir_all(&d).ok();
    }
}
