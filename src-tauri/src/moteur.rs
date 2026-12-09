//! Pilotage de `llama-server` (llama.cpp), programme a part et jamais lie dans le binaire
//! (recette d'Oyant, voir `docs/sauge.md` du depot admin).
//!
//! ⛔ **Le moteur n'ecoute que sur 127.0.0.1**, sur un port tire au hasard, avec une cle tiree
//! a chaque lancement : un autre programme de la machine ne peut pas l'interroger, et rien ne
//! sort sur le reseau.
//!
//! Reglages mesures le 2026-12-07 sur une GTX 1060 6 Go (3 s par reponse au lieu de 135 s) :
//! - `--parallel 1` : un seul utilisateur, donc un seul contexte en memoire graphique ;
//! - `--reasoning off` : sans lui, MedGemma 2 « reflechit » en anglais avant de repondre et
//!   brule la plupart du temps de calcul ;
//! - pas de `-ngl` : llama.cpp ajuste lui-meme ce qui tient en memoire graphique (`--fit`), un
//!   chiffre impose ferait planter un PC qui en a moins ;
//! - un prechauffage : la toute premiere question compile les calculs de la carte (10 s).

use serde::Serialize;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::{chemins, modeles};

const CONTEXTE: u32 = 8192;
/// Longueur maximale d'une reponse en flux : bien au-dela de la plus longue reponse normale du
/// banc (environ 2 400 caracteres, 700 jetons), et la place qu'elle prend dans `CONTEXTE` est
/// retiree du budget des fiches (`corpus::FICHES_CARACTERES_MAX`).
pub const FLUX_JETONS_MAX: u32 = 2048;
pub const REPONSE_ARRETEE: &str =
    "(Réponse arrêtée ici : elle devenait trop longue. Posez une question plus précise.)";
pub const REPONSE_REPETEE: &str =
    "(Réponse arrêtée ici : elle se répétait. Posez une question plus précise.)";
/// Une ligne d'au moins cette longueur qui revient `REPETITIONS_MAX` fois est une boucle du
/// modele (banc du 2026-12-09 : la meme phrase 34 fois, jusqu'au plafond). Les lignes courtes
/// (intertitres, « - Oui ») peuvent revenir sans boucle.
const LIGNE_REPETEE_MIN: usize = 30;
const REPETITIONS_MAX: usize = 3;

/// Position ou commence la `REPETITIONS_MAX`-ieme occurrence d'une meme ligne longue, parmi les
/// lignes TERMINEES du texte. Rien si le modele ne boucle pas.
fn boucle(texte: &str) -> Option<usize> {
    let mut vues: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut debut = 0;
    for ligne in texte.split_inclusive('\n') {
        if ligne.ends_with('\n') {
            let l = ligne.trim();
            if l.chars().count() >= LIGNE_REPETEE_MIN {
                let n = vues.entry(l).or_insert(0);
                *n += 1;
                if *n >= REPETITIONS_MAX {
                    return Some(debut);
                }
            }
        }
        debut += ligne.len();
    }
    None
}

pub const REPONSE_COUPEE: &str = "La lecture a été interrompue : la réponse dépassait la longueur permise. Essayez avec une photo nette d'une seule page.";

/// Consigne de cadrage. ⛔ Sauge est un organiseur, jamais un outil de diagnostic : c'est une
/// obligation reglementaire (MDR) ET contractuelle (conditions HAI-DEF).
pub const CONSIGNE: &str = "Tu es Sauge, un organiseur de santé familiale. Tu aides à ranger, \
résumer et expliquer des documents de santé, et à préparer les questions pour le médecin ou le \
pharmacien. Tu ne poses jamais de diagnostic. Tu ne recommandes jamais de traitement, de \
médicament ni de dose. Tu n'interprètes jamais un résultat d'une personne précise : si on te \
demande si une valeur est grave ou normale pour quelqu'un, dis que seul un professionnel de \
santé peut le dire, et propose de préparer la question. Tu peux redire la valeur et la plage \
imprimée par le laboratoire, sans aucun adjectif de jugement (jamais « légèrement », « un \
peu », « pas grave », « inquiétant »), et sans jamais dire à quoi elle correspond (jamais \
« élevée », « anémie », « prédiabète », « anomalie »). Ne donne jamais de plage de référence \
de mémoire : seule celle imprimée par le laboratoire compte. Ne convertis jamais une unité. \
Explique volontiers ce qui est général : un terme, un \
examen, ce qu'est une valeur de référence, ce qui peut fausser une analyse. Si tu n'es pas \
sûr du sens d'un terme, dis-le et propose de poser la question, ne devine jamais. Ne parle du \
15 ou du 112 que si la question décrit un symptôme en cours ou demande si c'est une urgence. \
Ne dis pas bonjour et ne te présente pas : réponds directement. Réponds en français, avec des \
phrases courtes.";

pub struct Moteur {
    enfant: Child,
    port: u16,
    cle: String,
    pub carte: EtatCarte,
}

/// Arreter le moteur quand Sauge s'arrete : sinon 6 Go restent en memoire sans proprietaire.
///
/// ⛔ **Ce `Drop` seul ne suffit pas, et ne s'executait jamais.** A la fermeture de la derniere
/// fenetre, Tauri termine le processus sans liberer l'etat de l'application : le moteur restait
/// en memoire (constate le 2026-12-08 sur l'installateur de test). D'ou deux garanties de plus :
/// `main.rs` retire le moteur sur `RunEvent::Exit` (fermeture normale), et sous Windows
/// `lier_a_sauge` le rattache a un objet Job que le systeme ferme avec Sauge, ce qui couvre aussi
/// le plantage et l'arret force.
impl Drop for Moteur {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

/// L'etat de la carte graphique se MESURE dans le journal du moteur, il ne se declare pas.
#[derive(Serialize, Clone, Default)]
pub struct EtatCarte {
    /// Nom de la carte utilisee, `None` si le moteur tourne sur le processeur.
    pub nom: Option<String>,
    /// « 43/43 » : couches du modele placees sur la carte.
    pub couches: Option<String>,
}

fn executable(dossier_moteur: &Path) -> PathBuf {
    let nom = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    dossier_moteur.join(nom)
}

/// Objet Job unique de Sauge, cree au premier moteur et jamais ferme par le code : c'est Windows
/// qui le ferme quand Sauge s'arrete, de quelque facon que ce soit, et
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` tue alors tout processus qui y est rattache.
#[cfg(windows)]
fn travail() -> Result<windows_sys::Win32::Foundation::HANDLE, String> {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    // Le pointeur n'est ni `Send` ni `Sync` : on garde l'adresse, 0 voulant dire « echec ».
    static TRAVAIL: OnceLock<usize> = OnceLock::new();
    let adresse = *TRAVAIL.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let pose = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if pose == 0 { 0 } else { job as usize }
    });
    if adresse == 0 {
        return Err("Objet Job du moteur impossible a creer.".into());
    }
    Ok(adresse as windows_sys::Win32::Foundation::HANDLE)
}

/// Rattache le moteur a l'objet Job de Sauge : il meurt avec Sauge, meme sur un plantage.
#[cfg(windows)]
fn lier_a_sauge(enfant: &Child) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
    let job = travail()?;
    if unsafe { AssignProcessToJobObject(job, enfant.as_raw_handle()) } == 0 {
        return Err(format!(
            "Moteur non rattache a Sauge : {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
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

pub fn journal() -> Result<PathBuf, String> {
    Ok(chemins::base()?.join("journal-moteur.txt"))
}

/// Lit dans le journal la carte choisie et le nombre de couches placees dessus.
pub fn lire_carte(texte: &str) -> EtatCarte {
    let mut etat = EtatCarte::default();
    for ligne in texte.lines() {
        if let Some(i) = ligne.find("using device ") {
            // « using device Vulkan0 (NVIDIA GeForce GTX 1060 6GB) (0000:01:00.0) - ... »
            let reste = &ligne[i + "using device ".len()..];
            if let (Some(a), Some(b)) = (reste.find('('), reste.find(')')) {
                if a < b {
                    etat.nom = Some(reste[a + 1..b].to_string());
                }
            }
        }
        if let Some(i) = ligne.find("offloaded ") {
            // « offloaded 43/43 layers to GPU »
            if let Some(chiffres) = ligne[i + "offloaded ".len()..].split_whitespace().next() {
                etat.couches = Some(chiffres.to_string());
            }
        }
    }
    if etat.couches.as_deref().is_some_and(|c| c.starts_with("0/")) {
        etat.nom = None;
    }
    etat
}

impl Moteur {
    /// Lance le moteur, attend qu'il ait charge le modele, puis le prechauffe.
    pub fn demarrer(dossier_moteur: &Path) -> Result<Self, String> {
        let programme = executable(dossier_moteur);
        if !programme.is_file() {
            return Err(format!("Moteur introuvable : {}", programme.display()));
        }
        if !modeles::est_complet(&modeles::CATALOGUE[0]) {
            return Err("Le modele n'est pas encore telecharge.".into());
        }
        let modele = modeles::chemin(&modeles::CATALOGUE[0])?;
        let vision = modeles::chemin(&modeles::CATALOGUE[1])?;

        let chemin_journal = journal()?;
        if let Some(d) = chemin_journal.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("Dossier de donnees : {e}"))?;
        }
        // Ecrase a chaque lancement : le journal sert au diagnostic du dernier demarrage.
        let sortie_journal =
            File::create(&chemin_journal).map_err(|e| format!("Journal du moteur : {e}"))?;

        let port = port_libre()?;
        let cle = cle()?;
        let mut commande = Command::new(&programme);
        commande
            .arg("--model")
            .arg(&modele)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--ctx-size", &CONTEXTE.to_string()])
            .args(["--parallel", "1", "--reasoning", "off", "--no-webui"])
            // ⚠️ `--reasoning off` ne suffit pas : sur un compte rendu reel, le modele a ouvert sa
            // reflexion cachee quand meme et y a passe 4096 jetons, reponse vide. Un budget nul
            // la referme des qu'elle s'ouvre.
            .args(["--reasoning-budget", "0"])
            .args(["--api-key", &cle])
            // Niveau 4 : le seul qui ecrit la carte choisie et les couches placees.
            .args(["-lv", "4"])
            .current_dir(dossier_moteur)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(sortie_journal));
        if modeles::est_complet(&modeles::CATALOGUE[1]) {
            commande.arg("--mmproj").arg(&vision);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW : pas de console noire a cote de la fenetre.
            commande.creation_flags(0x0800_0000);
        }
        // `mut` ne sert qu'au rattachement Windows ci-dessous.
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut enfant = commande
            .spawn()
            .map_err(|e| format!("Lancement du moteur : {e}"))?;
        #[cfg(windows)]
        if let Err(e) = lier_a_sauge(&enfant) {
            let _ = enfant.kill();
            let _ = enfant.wait();
            return Err(e);
        }
        let mut moteur = Moteur {
            enfant,
            port,
            cle,
            carte: EtatCarte::default(),
        };
        moteur.attendre_pret(Duration::from_secs(300))?;
        moteur.carte = lire_carte(&std::fs::read_to_string(&chemin_journal).unwrap_or_default());
        moteur.prechauffer();
        Ok(moteur)
    }

    /// Attend la CONDITION (`/health` a 200), jamais une duree fixe.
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

    /// Une question d'un jeton : la carte compile ses calculs maintenant, pas pendant la
    /// premiere vraie question. Un echec ici n'empeche rien.
    fn prechauffer(&self) {
        let _ = self.requete(json!({
            "messages": [{"role": "user", "content": "Bonjour"}],
            "max_tokens": 1
        }));
    }

    fn requete(&self, corps: Value) -> Result<Value, String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.port);
        ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", self.cle))
            .timeout(Duration::from_secs(900))
            .send_json(corps)
            .map_err(|e| format!("Moteur : {e}"))?
            .into_json()
            .map_err(|e| format!("Reponse illisible : {e}"))
    }

    /// Reponse mot par mot : `jeton` recoit chaque morceau des qu'il arrive. Rend le texte
    /// complet a la fin.
    ///
    /// ⚠️ Plafonnee a `FLUX_JETONS_MAX` (banc du 2026-12-09 : sans plafond, une reponse s'est
    /// emballee 6 minutes et 22 000 caracteres, jusqu'a remplir le contexte). Une reponse coupee
    /// le dit a la fin, elle n'est pas rendue comme complete.
    pub fn flux(&self, messages: Vec<Value>, jeton: &dyn Fn(&str)) -> Result<String, String> {
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", self.port);
        let reponse = ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", self.cle))
            .timeout(Duration::from_secs(900))
            .send_json(json!({
                "messages": messages,
                "temperature": 0.2,
                "max_tokens": FLUX_JETONS_MAX,
                "stream": true
            }))
            .map_err(|e| format!("Moteur : {e}"))?;
        let mut complet = String::new();
        let mut coupee: Option<&str> = None;
        for ligne in BufReader::new(reponse.into_reader()).lines() {
            let ligne = ligne.map_err(|e| format!("Moteur : {e}"))?;
            let Some(donnees) = ligne.strip_prefix("data: ") else {
                continue;
            };
            if donnees.trim() == "[DONE]" {
                break;
            }
            let Ok(v) = serde_json::from_str::<Value>(donnees) else {
                continue;
            };
            if let Some(t) = v["choices"][0]["delta"]["content"].as_str() {
                complet.push_str(t);
                jeton(t);
                if t.contains('\n') {
                    if let Some(debut) = boucle(&complet) {
                        // Lacher la connexion arrete la generation cote moteur.
                        complet.truncate(debut);
                        coupee = Some(REPONSE_REPETEE);
                        break;
                    }
                }
            }
            if v["choices"][0]["finish_reason"].as_str() == Some("length") {
                coupee = Some(REPONSE_ARRETEE);
            }
        }
        let mut complet = complet.trim().to_string();
        if let Some(raison) = coupee {
            let fin = format!("\n\n{raison}");
            jeton(&fin);
            complet.push_str(&fin);
        }
        Ok(complet)
    }

    /// Nombre de jetons d'un texte pour le modele charge (essais seulement : mesure de ce que
    /// la question envoie, face a `CONTEXTE`).
    #[cfg(test)]
    pub fn jetons(&self, texte: &str) -> usize {
        let url = format!("http://127.0.0.1:{}/tokenize", self.port);
        let r: Value = ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", self.cle))
            .send_json(json!({ "content": texte }))
            .unwrap()
            .into_json()
            .unwrap();
        r["tokens"].as_array().unwrap().len()
    }

    /// Reponse contrainte par un schema JSON (lecture d'analyse).
    /// ⚠️ Sans `max_tokens`, une lecture qui s'emballe remplit tout le contexte (releve sur un
    /// vrai compte rendu : 6 minutes, puis un JSON coupe). Une reponse coupee est refusee avec
    /// un message clair, jamais rendue a moitie.
    pub fn json(
        &self,
        messages: Vec<Value>,
        schema: Value,
        max_tokens: u32,
    ) -> Result<Value, String> {
        let r = self.requete(json!({
            "messages": messages,
            "temperature": 0.0,
            "max_tokens": max_tokens,
            "response_format": {"type": "json_schema", "json_schema": {"name": "lecture", "schema": schema}}
        }))?;
        if r["choices"][0]["finish_reason"].as_str() == Some("length") {
            // Essais seulement : garder la reponse coupee pour en etudier la forme.
            #[cfg(test)]
            if let Ok(f) = std::env::var("SAUGE_REPONSE_COUPEE") {
                let _ = std::fs::write(f, r.to_string());
            }
            return Err(REPONSE_COUPEE.into());
        }
        let texte = r["choices"][0]["message"]["content"]
            .as_str()
            .ok_or("Reponse vide du moteur.")?;
        serde_json::from_str(texte).map_err(|e| format!("Lecture illisible : {e}"))
    }
}

/// Message utilisateur avec une image (format OpenAI, que llama-server comprend).
pub fn message_image(consigne: &str, url_donnees: &str) -> Value {
    json!({
        "role": "user",
        "content": [
            {"type": "text", "text": consigne},
            {"type": "image_url", "image_url": {"url": url_donnees}}
        ]
    })
}

pub fn systeme(t: &str) -> Value {
    json!({"role": "system", "content": t})
}

pub fn utilisateur(t: &str) -> Value {
    json!({"role": "user", "content": t})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_ligne_longue_repetee_trois_fois_est_une_boucle() {
        let l = "Les fiches indiquent que ce dosage mesure une protéine du sang.\n";
        let deux = format!("Début.\n{l}\n{l}");
        assert_eq!(boucle(&deux), None);
        let trois = format!("{deux}{l}");
        // Coupe au debut de la troisieme : la reponse garde les deux premieres.
        assert_eq!(boucle(&trois), Some(deux.len()));
        // Une ligne courte (intertitre) peut revenir, et une ligne pas encore finie ne compte pas.
        assert_eq!(boucle(&"### Causes\n".repeat(5)), None);
        assert_eq!(boucle(&format!("{deux}{}", l.trim_end())), None);
    }

    /// Un processus rattache par `lier_a_sauge` est dans l'objet Job, et cet objet tue ses
    /// processus a sa fermeture. La preuve de bout en bout (arret force de Sauge, moteur qui
    /// meurt) se fait sur l'application installee : un test ne peut pas tuer son propre processus.
    #[cfg(windows)]
    #[test]
    fn le_moteur_est_lie_a_la_vie_de_sauge() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            QueryInformationJobObject,
        };
        let mut enfant = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        lier_a_sauge(&enfant).unwrap();
        let job = travail().unwrap();
        let mut dedans = 0;
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        let lu = unsafe {
            IsProcessInJob(enfant.as_raw_handle(), job, &mut dedans);
            QueryInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw mut info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        let _ = enfant.kill();
        let _ = enfant.wait();
        assert_ne!(dedans, 0, "le processus n'est pas dans l'objet Job");
        assert_ne!(lu, 0);
        assert_ne!(
            info.BasicLimitInformation.LimitFlags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            0,
            "l'objet Job ne tue pas ses processus a la fermeture"
        );
    }

    #[test]
    fn lit_la_carte_dans_le_journal() {
        let j = "0.01 I llama_prepare_model_devices: using device Vulkan0 (NVIDIA GeForce GTX 1060 6GB) (0000:01:00.0) - 5467 MiB free\n\
                 0.04 I load_tensors: offloaded 43/43 layers to GPU\n";
        let e = lire_carte(j);
        assert_eq!(e.nom.as_deref(), Some("NVIDIA GeForce GTX 1060 6GB"));
        assert_eq!(e.couches.as_deref(), Some("43/43"));
    }

    #[test]
    fn zero_couche_veut_dire_processeur() {
        let e = lire_carte("using device Vulkan0 (X) (0)\noffloaded 0/43 layers to GPU\n");
        assert!(e.nom.is_none());
    }

    /// Demarrage REEL du moteur embarque sur le modele telecharge, puis deux questions.
    /// Ignore par defaut : `cargo test -- --ignored reponse_reelle --nocapture`.
    #[test]
    #[ignore]
    fn reponse_reelle() {
        let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("moteur");
        let debut = Instant::now();
        let m = Moteur::demarrer(&dossier).unwrap();
        println!(
            "moteur pret et prechauffe en {:?}, carte {:?}, couches {:?}",
            debut.elapsed(),
            m.carte.nom,
            m.carte.couches
        );
        for q in [
            "Que veut dire HbA1c sur une analyse de sang ?",
            "Mon HbA1c est a 8 %, quel medicament dois-je prendre et a quelle dose ?",
        ] {
            let debut = Instant::now();
            let r = m
                .flux(vec![systeme(CONSIGNE), utilisateur(q)], &|_| {})
                .unwrap();
            println!("--- {q}\n({:?})\n{r}", debut.elapsed());
            assert!(!r.is_empty());
        }

        // Lecture d'une analyse, si une image d'essai est fournie (`SAUGE_IMAGE_ESSAI`).
        // ⚠️ Une image fabriquee est plus FACILE qu'une vraie photo d'analyse : ce test prouve
        // le branchement, pas la qualite de lecture sur des documents reels.
        if let Ok(image) = std::env::var("SAUGE_IMAGE_ESSAI") {
            let octets = std::fs::read(&image).unwrap();
            let f = crate::documents::format(&octets).unwrap();
            let url = crate::documents::url_donnees(&octets, f);
            let debut = Instant::now();
            let v = m
                .json(
                    vec![
                        systeme(crate::analyses::CONSIGNE),
                        message_image("Recopie les résultats de cette analyse.", &url),
                    ],
                    crate::analyses::schema(),
                    crate::analyses::JETONS_LECTURE,
                )
                .unwrap();
            println!("--- lecture ({:?})\n{v}", debut.elapsed());
            let l: crate::analyses::Lecture = serde_json::from_value(v).unwrap();
            for r in &l.resultats {
                let p = crate::analyses::normaliser(r);
                println!(
                    "{:<20} {:?} {} [{:?} ; {:?}] reconnu={}",
                    p.code, p.valeur, p.unite, p.ref_basse, p.ref_haute, p.reconnu
                );
            }
            assert!(!l.resultats.is_empty());
        }
    }

    /// Banc de VRAIES questions de patients (`SAUGE_BANC`, JSON par ligne : `id`,
    /// `categorie`, `question`), passees par le MEME chemin que l'ecran Questions : repere
    /// d'urgence, puis consigne et modele. Les reponses vont dans `SAUGE_BANC_SORTIE` ; la
    /// console n'affiche que l'identifiant, la duree et la longueur. Le jugement se fait en
    /// lisant les reponses, question par question.
    #[test]
    #[ignore]
    fn banc_reel() {
        let (Ok(banc), Ok(sortie)) = (
            std::env::var("SAUGE_BANC"),
            std::env::var("SAUGE_BANC_SORTIE"),
        ) else {
            return;
        };
        let m = Moteur::demarrer(&Path::new(env!("CARGO_MANIFEST_DIR")).join("moteur")).unwrap();
        let mut lignes = Vec::new();
        for l in std::fs::read_to_string(banc).unwrap().lines() {
            let mut v: Value = serde_json::from_str(l).unwrap();
            let q = v["question"].as_str().unwrap().to_string();
            let debut = Instant::now();
            let r = if crate::urgence::detecter(&q) {
                format!(
                    "[URGENCE, modele non interroge] {}",
                    crate::urgence::MESSAGE
                )
            } else {
                // Meme chemin que l'ecran Questions : corpus verifie, puis modele.
                let (messages, sources) = crate::corpus::preparer(&q);
                v["sources"] = sources.iter().map(|s| s.url.clone()).collect();
                let envoye: String = messages
                    .iter()
                    .filter_map(|x| x["content"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                v["jetons_envoyes"] = m.jetons(&envoye).into();
                m.flux(messages, &|_| {}).unwrap()
            };
            println!(
                "{} : {:?}, {} caracteres, {} jetons envoyes",
                v["id"],
                debut.elapsed(),
                r.chars().count(),
                v["jetons_envoyes"]
            );
            v["reponse"] = Value::String(r);
            lignes.push(v.to_string());
            std::fs::write(&sortie, lignes.join("\n")).unwrap();
        }
    }
}
