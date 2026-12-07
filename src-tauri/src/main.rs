//! Sauge : organiseur de sante familiale, entierement local.
//!
//! ⛔ **Sauge est un organiseur, jamais un outil de diagnostic** (reglement (UE) 2017/745 et
//! conditions HAI-DEF du modele). Ca vaut pour chaque fonction ajoutee ici.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chemins;
mod conditions;
mod modeles;
mod moteur;
mod urgence;

use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
struct Etat {
    moteur: Mutex<Option<moteur::Moteur>>,
    telechargement_en_cours: AtomicBool,
    arret: AtomicBool,
}

#[derive(Serialize)]
struct Resume {
    version: &'static str,
    conditions_acceptees: bool,
    modeles: Vec<modeles::EtatFichier>,
    moteur_pret: bool,
}

#[derive(Serialize)]
#[serde(tag = "type", content = "texte")]
enum Reponse {
    Urgence(&'static str),
    Texte(String),
}

#[tauri::command]
fn resume(etat: State<'_, Etat>) -> Resume {
    Resume {
        version: env!("SAUGE_VERSION"),
        conditions_acceptees: conditions::acceptees(),
        modeles: modeles::etat(),
        moteur_pret: etat.moteur.lock().map(|m| m.is_some()).unwrap_or(false),
    }
}

#[tauri::command]
fn accepter_conditions() -> Result<(), String> {
    conditions::accepter()
}

#[tauri::command]
async fn telecharger(app: AppHandle) -> Result<(), String> {
    if !conditions::acceptees() {
        return Err("Les conditions du modele doivent etre acceptees d'abord.".into());
    }
    let etat = app.state::<Etat>();
    if etat.telechargement_en_cours.swap(true, Ordering::SeqCst) {
        return Err("Un telechargement est deja en cours.".into());
    }
    etat.arret.store(false, Ordering::SeqCst);
    let app2 = app.clone();
    let resultat = tauri::async_runtime::spawn_blocking(move || {
        let etat = app2.state::<Etat>();
        for f in &modeles::CATALOGUE {
            modeles::telecharger(f, &etat.arret, &|p| {
                let _ = app2.emit("progression", p);
            })?;
        }
        Ok::<(), String>(())
    })
    .await;
    // Remis a zero quoi qu'il arrive, sinon un echec bloquerait tout nouvel essai.
    etat.telechargement_en_cours.store(false, Ordering::SeqCst);
    resultat.map_err(|e| e.to_string())?
}

#[tauri::command]
fn interrompre(etat: State<'_, Etat>) {
    etat.arret.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn demarrer_moteur(app: AppHandle) -> Result<(), String> {
    let dossier = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("moteur");
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app2.state::<Etat>();
        if etat.moteur.lock().map_err(|e| e.to_string())?.is_some() {
            return Ok(());
        }
        let m = moteur::Moteur::demarrer(&dossier)?;
        *etat.moteur.lock().map_err(|e| e.to_string())? = Some(m);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn demander(app: AppHandle, question: String) -> Result<Reponse, String> {
    // ⛔ Le repere d'urgence passe AVANT le modele, et le modele n'est pas interroge.
    if urgence::detecter(&question) {
        return Ok(Reponse::Urgence(urgence::MESSAGE));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app.state::<Etat>();
        let garde = etat.moteur.lock().map_err(|e| e.to_string())?;
        let m = garde.as_ref().ok_or("Le moteur n'est pas demarre.")?;
        m.demander(&question).map(|r| Reponse::Texte(r.texte))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(Etat::default())
        .invoke_handler(tauri::generate_handler![
            resume,
            accepter_conditions,
            telecharger,
            interrompre,
            demarrer_moteur,
            demander
        ])
        .run(tauri::generate_context!())
        .expect("Sauge n'a pas pu demarrer");
}
