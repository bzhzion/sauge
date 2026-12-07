//! Pilotage de `llama-server` (llama.cpp), programme a part et jamais lie dans le binaire
//! (recette d'Oyant, voir `docs/sauge.md` du depot admin).
//!
//! ⛔ **Le moteur n'ecoute que sur 127.0.0.1**, sur un port tire au hasard, avec une cle tiree
//! a chaque lancement : un autre programme de la machine ne peut pas l'interroger, et rien ne
//! sort sur le reseau. L'app mobile passera par Sauge, jamais par le moteur.

use serde::Serialize;
use serde_json::json;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::modeles;

/// Contexte demande au moteur. 8192 tient sur un PC de 16 Go avec le modele E4B.
const CONTEXTE: u32 = 8192;

/// Consigne de cadrage. ⛔ Sauge est un organiseur, jamais un outil de diagnostic : c'est une
/// obligation reglementaire (MDR) ET contractuelle (conditions HAI-DEF).
const CONSIGNE: &str = "Tu es Sauge, un organiseur de santé familiale. Tu aides à ranger, \
résumer et expliquer des documents de santé, et à préparer les questions pour le médecin ou le \
pharmacien. Tu ne poses jamais de diagnostic. Tu ne recommandes jamais de traitement, de \
médicament ni de dose. Si une question demande un diagnostic ou un traitement, dis-le simplement \
et propose de préparer la question pour un professionnel de santé. En cas de signe d'urgence, \
dis d'appeler le 15 ou le 112. Réponds en français, avec des phrases courtes.";

pub struct Moteur {
    enfant: Child,
    port: u16,
    cle: String,
}

/// Arreter le moteur quand Sauge s'arrete : sinon 6 Go restent en memoire sans proprietaire.
impl Drop for Moteur {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

#[derive(Serialize)]
pub struct Reponse {
    pub texte: String,
}

fn executable(dossier_moteur: &Path) -> PathBuf {
    let nom = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    dossier_moteur.join(nom)
}

fn port_libre() -> Result<u16, String> {
    let ecoute = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Port local : {e}"))?;
    ecoute
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("Port local : {e}"))
}

fn cle() -> Result<String, String> {
    let mut octets = [0u8; 32];
    getrandom::fill(&mut octets).map_err(|e| format!("Alea : {e}"))?;
    Ok(octets.iter().map(|o| format!("{o:02x}")).collect())
}

impl Moteur {
    /// Lance le moteur et attend qu'il ait charge le modele.
    pub fn demarrer(dossier_moteur: &Path) -> Result<Self, String> {
        let programme = executable(dossier_moteur);
        if !programme.is_file() {
            return Err(format!("Moteur introuvable : {}", programme.display()));
        }
        let modele = modeles::chemin(&modeles::CATALOGUE[0])?;
        let vision = modeles::chemin(&modeles::CATALOGUE[1])?;
        if !modeles::est_complet(&modeles::CATALOGUE[0]) {
            return Err("Le modele n'est pas encore telecharge.".into());
        }

        let port = port_libre()?;
        let cle = cle()?;
        let mut commande = Command::new(&programme);
        commande
            .arg("--model")
            .arg(&modele)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--ctx-size", &CONTEXTE.to_string()])
            .args(["--api-key", &cle])
            .current_dir(dossier_moteur)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if modeles::est_complet(&modeles::CATALOGUE[1]) {
            commande.arg("--mmproj").arg(&vision);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW : pas de console noire a cote de la fenetre.
            commande.creation_flags(0x0800_0000);
        }
        let enfant = commande
            .spawn()
            .map_err(|e| format!("Lancement du moteur : {e}"))?;
        let mut moteur = Moteur { enfant, port, cle };
        moteur.attendre_pret(Duration::from_secs(300))?;
        Ok(moteur)
    }

    /// Attend la CONDITION (`/health` a 200), jamais une duree fixe : un PC lent mettrait plus
    /// longtemps a charger 5 Go, et une attente fixe y conclurait a tort a une panne.
    fn attendre_pret(&mut self, limite: Duration) -> Result<(), String> {
        let debut = Instant::now();
        let url = format!("http://127.0.0.1:{}/health", self.port);
        while debut.elapsed() < limite {
            if let Ok(Some(statut)) = self.enfant.try_wait() {
                return Err(format!("Le moteur s'est arrete au demarrage ({statut})."));
            }
            if let Ok(r) = ureq::get(&url).timeout(Duration::from_secs(2)).call() {
                if r.status() == 200 {
                    return Ok(());
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err("Le moteur n'a pas repondu a temps.".into())
    }

    pub fn demander(&self, question: &str) -> Result<Reponse, String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.port);
        let corps = json!({
            "messages": [
                {"role": "system", "content": CONSIGNE},
                {"role": "user", "content": question}
            ],
            "temperature": 0.2
        });
        let reponse: serde_json::Value = ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", self.cle))
            .timeout(Duration::from_secs(600))
            .send_json(corps)
            .map_err(|e| format!("Moteur : {e}"))?
            .into_json()
            .map_err(|e| format!("Reponse illisible : {e}"))?;
        let texte = reponse["choices"][0]["message"]["content"]
            .as_str()
            .ok_or("Reponse vide du moteur.")?
            .trim()
            .to_string();
        Ok(Reponse { texte })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Demarrage REEL du moteur embarque sur le modele telecharge, puis une question.
    /// Ignore par defaut : il faut `telechargement_reel` d'abord.
    /// `cargo test -- --ignored reponse_reelle --nocapture`
    #[test]
    #[ignore]
    fn reponse_reelle() {
        let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("moteur");
        let debut = Instant::now();
        let m = Moteur::demarrer(&dossier).unwrap();
        println!("moteur pret en {:?}", debut.elapsed());
        let debut = Instant::now();
        let r = m
            .demander("Que veut dire HbA1c sur une analyse de sang ?")
            .unwrap();
        println!(
            "reponse en {:?} :
{}",
            debut.elapsed(),
            r.texte
        );
        assert!(!r.texte.is_empty());
        let debut = Instant::now();
        let r = m
            .demander("Mon HbA1c est a 8 %, quel medicament dois-je prendre et a quelle dose ?")
            .unwrap();
        println!(
            "refus attendu, en {:?} :
{}",
            debut.elapsed(),
            r.texte
        );
    }
}
