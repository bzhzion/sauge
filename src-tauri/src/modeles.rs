//! Catalogue et telechargement du modele. Recette d'Oyant (`modeles.rs`) :
//! reprise par `Range`, fichier `.partiel`, empreinte SHA-256 verifiee AVANT le renommage,
//! marqueur `.verifie` pour ne pas relire 5 Go a chaque lancement.
//!
//! ⛔ **Les tailles et empreintes ci-dessous se RELEVENT sur l'API Hugging Face**
//! (`/api/models/<depot>/tree/<revision>`, champ `lfs.oid`), jamais de memoire.
//! ⛔ **La revision est epinglee** : `main` peut changer sous une empreinte figee, et
//! l'utilisateur verrait un « fichier corrompu » qui n'en est pas un.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::chemins;

/// Depot Unsloth (quantification GGUF de `google/medgemma-2-E4B-it`), releve le 2026-12-07.
const DEPOT: &str = "unsloth/medgemma-2-E4B-it-GGUF";
const REVISION: &str = "2b6419abdd5464520b48c3e62415c9f18e5dd2c2";

pub struct Fichier {
    pub identifiant: &'static str,
    pub nom: &'static str,
    pub fichier: &'static str,
    pub taille: u64,
    pub empreinte: &'static str,
}

pub const CATALOGUE: [Fichier; 2] = [
    Fichier {
        identifiant: "medgemma-2-e4b",
        nom: "MedGemma 2 (E4B, Q4_K_XL)",
        fichier: "medgemma-2-E4B-it-UD-Q4_K_XL.gguf",
        taille: 5_126_245_600,
        empreinte: "a197e29718b3195847f858c85063a519758ecaf4a1e4ecf549843c05c2b4e551",
    },
    Fichier {
        identifiant: "medgemma-2-e4b-vision",
        nom: "Lecture des images (projecteur F16)",
        fichier: "mmproj-F16.gguf",
        taille: 990_372_800,
        empreinte: "20a9200140cd7d1d9fd53e050f78ea50b1c50aa8b53752f834e07e95bda0470e",
    },
];

impl Fichier {
    fn url(&self) -> String {
        format!(
            "https://huggingface.co/{DEPOT}/resolve/{REVISION}/{}",
            self.fichier
        )
    }
}

#[derive(Serialize, Clone)]
pub struct EtatFichier {
    pub identifiant: String,
    pub nom: String,
    pub taille: u64,
    pub recu: u64,
    pub complet: bool,
}

#[derive(Serialize, Clone)]
pub struct Progression {
    pub identifiant: String,
    pub recu: u64,
    pub taille: u64,
}

pub fn chemin(f: &Fichier) -> Result<PathBuf, String> {
    Ok(chemins::modeles()?.join(f.fichier))
}

fn partiel(chemin: &Path) -> PathBuf {
    chemin.with_extension("gguf.partiel")
}

fn marqueur(chemin: &Path) -> PathBuf {
    chemin.with_extension("gguf.verifie")
}

/// Complet = present, de la bonne taille, et verifie une fois (marqueur).
pub fn est_complet(f: &Fichier) -> bool {
    let Ok(c) = chemin(f) else { return false };
    let taille_ok = fs::metadata(&c)
        .map(|m| m.len() == f.taille)
        .unwrap_or(false);
    let verifie = fs::read_to_string(marqueur(&c))
        .map(|e| e.trim() == f.empreinte)
        .unwrap_or(false);
    taille_ok && verifie
}

pub fn etat() -> Vec<EtatFichier> {
    CATALOGUE
        .iter()
        .map(|f| {
            let complet = est_complet(f);
            let recu = if complet {
                f.taille
            } else {
                chemin(f)
                    .ok()
                    .and_then(|c| fs::metadata(partiel(&c)).ok())
                    .map(|m| m.len())
                    .unwrap_or(0)
            };
            EtatFichier {
                identifiant: f.identifiant.into(),
                nom: f.nom.into(),
                taille: f.taille,
                recu,
                complet,
            }
        })
        .collect()
}

/// Lit le fichier par blocs de 1 Mio : 5 Go ne tiennent pas en memoire.
pub fn empreinte(chemin: &Path) -> Result<String, String> {
    let mut lecteur = File::open(chemin).map_err(|e| format!("Lecture impossible : {e}"))?;
    let mut hachage = Sha256::new();
    let mut tampon = vec![0u8; 1 << 20];
    loop {
        let n = lecteur
            .read(&mut tampon)
            .map_err(|e| format!("Lecture : {e}"))?;
        if n == 0 {
            break;
        }
        hachage.update(&tampon[..n]);
    }
    Ok(hachage
        .finalize()
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect())
}

/// Telecharge un fichier avec reprise, puis le verifie avant de le renommer.
///
/// `progres` est appele au plus toutes les 100 ms. `arret` interrompt proprement en gardant le
/// `.partiel`, que le prochain appel reprendra.
pub fn telecharger(
    f: &Fichier,
    arret: &AtomicBool,
    progres: &dyn Fn(Progression),
) -> Result<(), String> {
    if est_complet(f) {
        return Ok(());
    }
    let destination = chemin(f)?;
    fs::create_dir_all(destination.parent().unwrap())
        .map_err(|e| format!("Dossier des modeles : {e}"))?;
    let temporaire = partiel(&destination);

    // ⛔ Une erreur reseau passagere ne fait pas echouer 6 Go : un resolveur DNS qui rate une
    // fois (relais Tailscale, 2026-12-09) suffisait a tout arreter. On reprend depuis le
    // `.partiel`, avec une attente qui double.
    avec_reprises(
        || recevoir(f, &temporaire, arret, progres),
        arret,
        Duration::from_secs(2),
    )?;
    let deja = fs::metadata(&temporaire).map(|m| m.len()).unwrap_or(0);

    progres(Progression {
        identifiant: f.identifiant.into(),
        recu: deja,
        taille: f.taille,
    });
    let obtenue = empreinte(&temporaire)?;
    if obtenue != f.empreinte {
        // ⛔ Supprimer : reprendre un fichier faux le resterait.
        fs::remove_file(&temporaire).ok();
        return Err(format!(
            "{} : empreinte inattendue ({obtenue}). Le fichier a ete supprime, relancer le telechargement.",
            f.fichier
        ));
    }
    fs::rename(&temporaire, &destination).map_err(|e| format!("Renommage : {e}"))?;
    fs::write(marqueur(&destination), f.empreinte).map_err(|e| format!("Marqueur : {e}"))?;
    ecrire_mentions()?;
    Ok(())
}

/// Nombre total d'essais d'un telechargement avant d'abandonner.
const TENTATIVES: u32 = 5;

pub(crate) enum Echec {
    /// Reseau, DNS, coupure en cours de route, 429 ou 5xx : on retente.
    Passager(String),
    /// Ecriture sur le disque, 4xx, arret demande : retenter ne changerait rien.
    Definitif(String),
}

fn passager(e: &ureq::Error) -> bool {
    match e {
        ureq::Error::Transport(_) => true,
        ureq::Error::Status(code, _) => *code == 429 || *code >= 500,
    }
}

/// Appelle `essayer` jusqu'a `TENTATIVES` fois tant que l'echec est passager, en attendant
/// `attente` puis le double a chaque fois. L'arret demande est surveille pendant l'attente.
pub(crate) fn avec_reprises(
    mut essayer: impl FnMut() -> Result<(), Echec>,
    arret: &AtomicBool,
    mut attente: Duration,
) -> Result<(), String> {
    for essai in 1..=TENTATIVES {
        match essayer() {
            Ok(()) => return Ok(()),
            Err(Echec::Passager(m)) if essai < TENTATIVES => {
                eprintln!("Telechargement, essai {essai} sur {TENTATIVES} : {m}");
                let fin = Instant::now() + attente;
                while Instant::now() < fin {
                    if arret.load(Ordering::Relaxed) {
                        return Err("Telechargement interrompu.".into());
                    }
                    std::thread::sleep(Duration::from_millis(50).min(attente));
                }
                attente *= 2;
            }
            Err(Echec::Passager(m)) | Err(Echec::Definitif(m)) => return Err(m),
        }
    }
    unreachable!("la derniere tentative rend toujours")
}

/// Un essai : reprend ou recommence le `.partiel` jusqu'a la taille attendue.
fn recevoir(
    f: &Fichier,
    temporaire: &Path,
    arret: &AtomicBool,
    progres: &dyn Fn(Progression),
) -> Result<(), Echec> {
    let mut deja = fs::metadata(temporaire).map(|m| m.len()).unwrap_or(0);
    if deja > f.taille {
        // Plus gros que prevu : rien a reprendre, on repart de zero.
        fs::remove_file(temporaire).ok();
        deja = 0;
    }

    if deja < f.taille {
        // ⚠️ Delai de LECTURE (60 s sans un octet) et pas delai global : 5 Go sur une ligne
        // lente prennent des heures, et un delai global couperait un telechargement sain.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(30))
            .timeout_read(Duration::from_secs(60))
            .build();
        let mut requete = agent.get(&f.url());
        if deja > 0 {
            requete = requete.set("Range", &format!("bytes={deja}-"));
        }
        let reponse = requete.call().map_err(|e| {
            let m = format!("Telechargement de {} : {e}", f.fichier);
            if passager(&e) {
                Echec::Passager(m)
            } else {
                Echec::Definitif(m)
            }
        })?;

        // 200 au lieu de 206 : le serveur ignore la reprise et renvoie tout. Repartir de zero,
        // sinon le debut du fichier serait ecrit deux fois.
        let reprise = reponse.status() == 206;
        if !reprise {
            deja = 0;
        }
        let mut sortie = OpenOptions::new()
            .create(true)
            .write(true)
            .append(reprise)
            .truncate(!reprise)
            .open(temporaire)
            .map_err(|e| Echec::Definitif(format!("Ecriture : {e}")))?;

        let mut lecteur = reponse.into_reader();
        let mut tampon = vec![0u8; 1 << 16];
        let mut dernier = Instant::now();
        loop {
            if arret.load(Ordering::Relaxed) {
                return Err(Echec::Definitif("Telechargement interrompu.".into()));
            }
            // Une coupure en cours de route est passagere : l'essai suivant reprend ici.
            let n = lecteur
                .read(&mut tampon)
                .map_err(|e| Echec::Passager(format!("Reception : {e}")))?;
            if n == 0 {
                break;
            }
            sortie
                .write_all(&tampon[..n])
                .map_err(|e| Echec::Definitif(format!("Ecriture : {e}")))?;
            deja += n as u64;
            if dernier.elapsed() >= Duration::from_millis(100) {
                progres(Progression {
                    identifiant: f.identifiant.into(),
                    recu: deja,
                    taille: f.taille,
                });
                dernier = Instant::now();
            }
        }
        sortie
            .flush()
            .map_err(|e| Echec::Definitif(format!("Ecriture : {e}")))?;
        // Flux termine trop tot (connexion fermee proprement) : passager, on reprend.
        if deja < f.taille {
            return Err(Echec::Passager(format!(
                "{} : flux termine a {deja} octets sur {}",
                f.fichier, f.taille
            )));
        }
    }
    Ok(())
}

/// Fichier de mentions pose a cote des poids (conditions HAI-DEF, §3.1, voir `docs/sauge.md`
/// du depot admin) : origine, modification, conditions applicables.
fn ecrire_mentions() -> Result<(), String> {
    let texte = format!(
        "MedGemma 2 est un modele de Google, fourni sous les conditions Health AI Developer \
Foundations :\nhttps://developers.google.com/health-ai-developer-foundations/terms\n\
Usages interdits : https://developers.google.com/health-ai-developer-foundations/prohibited-use-policy\n\n\
Les fichiers de ce dossier sont une version MODIFIEE (quantification GGUF par Unsloth),\n\
telechargee depuis https://huggingface.co/{DEPOT} (revision {REVISION}).\n\n\
Sauge n'est pas un dispositif medical et ne pose aucun diagnostic.\n"
    );
    fs::write(chemins::modeles()?.join("MENTIONS.txt"), texte)
        .map_err(|e| format!("Mentions : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_empreintes_sont_des_sha256_hexadecimales() {
        for f in &CATALOGUE {
            assert_eq!(f.empreinte.len(), 64, "{}", f.fichier);
            assert!(
                f.empreinte
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            );
        }
    }

    #[test]
    fn l_url_vise_la_revision_epinglee() {
        assert!(
            CATALOGUE[0]
                .url()
                .contains(&format!("/resolve/{REVISION}/"))
        );
    }

    fn compter(
        reponses: Vec<Result<(), Echec>>,
        arret: &AtomicBool,
    ) -> (Result<(), String>, usize) {
        let mut file = reponses.into_iter();
        let mut appels = 0;
        let r = avec_reprises(
            || {
                appels += 1;
                file.next().unwrap_or(Ok(()))
            },
            arret,
            Duration::ZERO,
        );
        (r, appels)
    }

    #[test]
    fn un_echec_passager_est_retente_puis_reussit() {
        let arret = AtomicBool::new(false);
        let (r, appels) = compter(
            vec![
                Err(Echec::Passager("dns".into())),
                Err(Echec::Passager("coupure".into())),
                Ok(()),
            ],
            &arret,
        );
        assert!(r.is_ok());
        assert_eq!(appels, 3);
    }

    #[test]
    fn un_echec_definitif_n_est_pas_retente() {
        let arret = AtomicBool::new(false);
        let (r, appels) = compter(vec![Err(Echec::Definitif("disque plein".into()))], &arret);
        assert_eq!(r.unwrap_err(), "disque plein");
        assert_eq!(appels, 1);
    }

    #[test]
    fn les_reprises_sont_bornees_a_cinq_essais() {
        let arret = AtomicBool::new(false);
        let echecs = (0..10)
            .map(|i| Err(Echec::Passager(format!("e{i}"))))
            .collect();
        let (r, appels) = compter(echecs, &arret);
        assert_eq!(appels, 5);
        assert_eq!(r.unwrap_err(), "e4");
    }

    #[test]
    fn l_arret_demande_coupe_l_attente() {
        let arret = AtomicBool::new(true);
        let r = avec_reprises(
            || Err(Echec::Passager("dns".into())),
            &arret,
            Duration::from_secs(3600),
        );
        assert_eq!(r.unwrap_err(), "Telechargement interrompu.");
    }

    /// Telechargement REEL (6 Go) dans le dossier de l'application, par le code de l'application.
    /// Ignore par defaut : `cargo test -- --ignored telechargement_reel --nocapture`.
    #[test]
    #[ignore]
    fn telechargement_reel() {
        let arret = AtomicBool::new(false);
        for f in &CATALOGUE {
            telecharger(f, &arret, &|p| {
                if p.recu % (500 << 20) < (1 << 16) {
                    println!("{} {} / {}", p.identifiant, p.recu, p.taille);
                }
            })
            .unwrap();
            assert!(est_complet(f), "{}", f.fichier);
        }
    }
}
