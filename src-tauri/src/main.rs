//! Sauge : organiseur de sante familiale, entierement local.
//!
//! ⛔ **Sauge est un organiseur, jamais un outil de diagnostic** (reglement (UE) 2017/745 et
//! conditions HAI-DEF du modele). Ca vaut pour chaque fonction ajoutee ici. Liste des
//! fonctions retenues et ecartees, avec leur motif : `docs/sauge.md` du depot admin.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analyses;
mod base;
mod chemins;
mod conditions;
mod corpus;
mod corpus_maj;
mod documents;
mod modeles;
mod moteur;
mod sauvegarde;
mod urgence;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

struct Etat {
    base: Mutex<Option<Connection>>,
    moteur: Mutex<Option<moteur::Moteur>>,
    telechargement_en_cours: AtomicBool,
    arret: AtomicBool,
    /// Pose apres un demarrage reussi. A part du verrou du moteur, que les reponses longues
    /// tiennent : un verrou occupe ne dit pas si le moteur est pret.
    moteur_pret: AtomicBool,
}

type R<T> = Result<T, String>;

fn base<'a>(etat: &'a State<'_, Etat>) -> R<MutexGuard<'a, Option<Connection>>> {
    let g = etat.base.lock().map_err(|e| e.to_string())?;
    if g.is_none() {
        return Err("Base du foyer indisponible.".into());
    }
    Ok(g)
}

/// Execute `f` avec le moteur demarre, dans un fil a part (les reponses prennent des
/// secondes, l'interface ne doit pas geler).
async fn avec_moteur<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&moteur::Moteur) -> R<T> + Send + 'static,
) -> R<T> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app.state::<Etat>();
        let garde = etat.moteur.lock().map_err(|e| e.to_string())?;
        let m = garde.as_ref().ok_or("Le moteur n'est pas demarre.")?;
        f(m)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize, Clone)]
struct Jeton {
    canal: String,
    texte: String,
}

fn emetteur(app: &AppHandle, canal: &str) -> impl Fn(&str) + use<> {
    let app = app.clone();
    let canal = canal.to_string();
    move |t: &str| {
        let _ = app.emit(
            "jeton",
            Jeton {
                canal: canal.clone(),
                texte: t.to_string(),
            },
        );
    }
}

// ── Mise en route : conditions, modele, moteur ───────────────────────────────────────────

#[derive(Serialize)]
struct Resume {
    version: &'static str,
    conditions_acceptees: bool,
    modeles: Vec<modeles::EtatFichier>,
    moteur_pret: bool,
    carte: Option<moteur::EtatCarte>,
}

#[tauri::command]
fn resume(etat: State<'_, Etat>) -> Resume {
    let carte = etat
        .moteur
        .try_lock()
        .ok()
        .and_then(|m| m.as_ref().map(|m| m.carte.clone()));
    Resume {
        version: env!("SAUGE_VERSION"),
        conditions_acceptees: conditions::acceptees(),
        modeles: modeles::etat(),
        moteur_pret: etat.moteur_pret.load(Ordering::SeqCst),
        carte,
    }
}

#[tauri::command]
fn accepter_conditions() -> R<()> {
    conditions::accepter()
}

#[tauri::command]
async fn telecharger(app: AppHandle) -> R<()> {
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
        // Le corpus complet vient avec le modele, dans le meme geste de l'utilisateur. Un
        // echec ne bloque rien : le socle embarque reste en service, et l'ecran « Fiches
        // verifiees » montre la version et permet de reessayer.
        if let Ok(Some(m)) = corpus_maj::verifier() {
            let _ = corpus_maj::installer(&m);
        }
        Ok::<(), String>(())
    })
    .await;
    // Remis a zero quoi qu'il arrive, sinon un echec bloquerait tout nouvel essai.
    etat.telechargement_en_cours.store(false, Ordering::SeqCst);
    resultat.map_err(|e| e.to_string())?
}

#[tauri::command]
fn corpus_etat() -> corpus::Etat {
    corpus::etat()
}

/// Seul acces reseau du corpus, toujours a la demande de l'utilisateur.
#[tauri::command]
async fn corpus_verifier() -> R<Option<corpus_maj::Manifeste>> {
    tauri::async_runtime::spawn_blocking(corpus_maj::verifier)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn corpus_installer() -> R<corpus::Etat> {
    tauri::async_runtime::spawn_blocking(|| match corpus_maj::verifier()? {
        Some(m) => corpus_maj::installer(&m),
        None => Ok(corpus::etat()),
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn interrompre(etat: State<'_, Etat>) {
    etat.arret.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn demarrer_moteur(app: AppHandle) -> R<moteur::EtatCarte> {
    #[allow(unused_mut)]
    let mut dossier = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("moteur");
    // En developpement seulement : avec la disposition recente de Cargo
    // (`target/debug/build/<paquet>/<hash>/out`), tauri-build recopie les ressources un niveau
    // trop bas (`target/debug/build/moteur`). On lit alors le dossier source. Jamais en release,
    // ou un moteur absent doit rester une erreur visible.
    #[cfg(debug_assertions)]
    if !dossier.is_dir() {
        dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("moteur");
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app2.state::<Etat>();
        let mut garde = etat.moteur.lock().map_err(|e| e.to_string())?;
        if let Some(m) = garde.as_ref() {
            return Ok(m.carte.clone());
        }
        let m = moteur::Moteur::demarrer(&dossier)?;
        let carte = m.carte.clone();
        *garde = Some(m);
        etat.moteur_pret.store(true, Ordering::SeqCst);
        Ok(carte)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ── Personnes ────────────────────────────────────────────────────────────────────────────

#[tauri::command]
fn personnes(etat: State<'_, Etat>) -> R<Vec<base::Personne>> {
    base::personnes(base(&etat)?.as_ref().unwrap())
}

#[tauri::command]
fn enregistrer_personne(etat: State<'_, Etat>, personne: base::Personne) -> R<i64> {
    base::enregistrer_personne(base(&etat)?.as_ref().unwrap(), &personne)
}

#[tauri::command]
fn supprimer_personne(etat: State<'_, Etat>, id: i64) -> R<()> {
    let fichiers = base::supprimer_personne(base(&etat)?.as_ref().unwrap(), id)?;
    for f in fichiers {
        documents::effacer(&f);
    }
    Ok(())
}

// ── Documents ────────────────────────────────────────────────────────────────────────────

#[tauri::command]
fn documents_de(etat: State<'_, Etat>, personne_id: i64) -> R<Vec<base::Document>> {
    base::documents(base(&etat)?.as_ref().unwrap(), personne_id)
}

#[tauri::command]
fn importer_document(
    etat: State<'_, Etat>,
    personne_id: i64,
    chemin: String,
    titre: String,
    genre: String,
    date_doc: Option<String>,
) -> R<i64> {
    let copie = documents::importer(&PathBuf::from(&chemin))?;
    let g = base(&etat)?;
    let r = base::ajouter_document(
        g.as_ref().unwrap(),
        &base::NouveauDocument {
            personne_id,
            titre: &titre,
            genre: &genre,
            date_doc: date_doc.as_deref().filter(|d| !d.is_empty()),
            fichier: &copie.fichier,
            nom_origine: &copie.nom_origine,
            texte: copie.texte.as_deref(),
        },
    );
    if r.is_err() {
        // Pas de fichier orphelin dans le dossier si la base a refuse.
        documents::effacer(&copie.fichier);
    }
    r
}

#[derive(Serialize)]
struct Apercu {
    image: Option<String>,
    texte: Option<String>,
}

#[tauri::command]
fn apercu_document(etat: State<'_, Etat>, id: i64) -> R<Apercu> {
    let g = base(&etat)?;
    let c = g.as_ref().unwrap();
    let d = base::document(c, id)?;
    let (octets, format) = documents::lire(&d.fichier)?;
    Ok(Apercu {
        image: format
            .est_image()
            .then(|| documents::url_donnees(&octets, format)),
        texte: base::texte_document(c, id)?,
    })
}

#[tauri::command]
fn ouvrir_document(app: AppHandle, etat: State<'_, Etat>, id: i64) -> R<()> {
    let d = base::document(base(&etat)?.as_ref().unwrap(), id)?;
    let chemin = documents::chemin(&d.fichier)?;
    app.opener()
        .open_path(chemin.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Ouverture : {e}"))
}

#[tauri::command]
fn supprimer_document(etat: State<'_, Etat>, id: i64) -> R<()> {
    let f = base::supprimer_document(base(&etat)?.as_ref().unwrap(), id)?;
    documents::effacer(&f);
    Ok(())
}

/// Ce que le modele recoit d'un document : son image, ou son texte s'il s'agit d'un PDF.
fn contenu_pour_modele(etat: &State<'_, Etat>, id: i64) -> R<(Option<String>, Option<String>)> {
    let g = base(etat)?;
    let c = g.as_ref().unwrap();
    let d = base::document(c, id)?;
    let (octets, format) = documents::lire(&d.fichier)?;
    if format.est_image() {
        Ok((Some(documents::url_donnees(&octets, format)), None))
    } else {
        let t = base::texte_document(c, id)?.ok_or(
            "Ce PDF ne contient pas de texte (c'est un scan). Importez plutot une photo de chaque page.",
        )?;
        Ok((None, Some(t)))
    }
}

#[derive(Serialize)]
struct LectureAnalyse {
    date: Option<String>,
    propositions: Vec<analyses::Proposee>,
}

/// Le modele RECOPIE les valeurs, le code les range ; rien n'est enregistre ici.
/// L'utilisateur verifie chaque ligne a cote du document, puis `enregistrer_valeurs`.
#[tauri::command]
async fn lire_analyse(app: AppHandle, document_id: i64) -> R<LectureAnalyse> {
    let (image, texte) = contenu_pour_modele(&app.state::<Etat>(), document_id)?;
    let (date, propositions) = avec_moteur(&app, move |m| {
        analyses::lire(m, image.as_deref(), texte.as_deref())
    })
    .await?;
    Ok(LectureAnalyse { date, propositions })
}

#[tauri::command]
fn enregistrer_valeurs(
    etat: State<'_, Etat>,
    personne_id: i64,
    valeurs: Vec<base::Valeur>,
) -> R<usize> {
    let mut g = base(&etat)?;
    base::enregistrer_valeurs(g.as_mut().unwrap(), personne_id, &valeurs)
}

#[tauri::command]
fn valeurs_de(etat: State<'_, Etat>, personne_id: i64) -> R<Vec<base::Valeur>> {
    base::valeurs(base(&etat)?.as_ref().unwrap(), personne_id)
}

#[tauri::command]
fn supprimer_valeur(etat: State<'_, Etat>, id: i64) -> R<()> {
    base::supprimer_valeur(base(&etat)?.as_ref().unwrap(), id)
}

const CONSIGNE_RESUME: &str = "Résume ce document de santé en langage simple, pour une \
personne qui n'est pas médecin. N'ajoute rien qui n'est pas écrit dans le document. Ne donne \
aucun avis, aucun diagnostic, aucun conseil de traitement. Termine par une courte liste des \
mots difficiles du document, chacun expliqué en une phrase.";

#[tauri::command]
async fn resumer_document(app: AppHandle, document_id: i64, canal: String) -> R<String> {
    let (image, texte) = contenu_pour_modele(&app.state::<Etat>(), document_id)?;
    let jeton = emetteur(&app, &canal);
    let resume = avec_moteur(&app, move |m| {
        let mut messages = vec![moteur::systeme(moteur::CONSIGNE)];
        match (image, texte) {
            (Some(url), _) => messages.push(moteur::message_image(CONSIGNE_RESUME, &url)),
            (_, Some(t)) => {
                messages.push(moteur::utilisateur(&format!("{CONSIGNE_RESUME}\n\n{t}")))
            }
            _ => return Err("Document vide.".into()),
        }
        m.flux(messages, &jeton)
    })
    .await?;
    base::enregistrer_resume(
        app.state::<Etat>()
            .base
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .ok_or("Base du foyer indisponible.")?,
        document_id,
        &resume,
    )?;
    Ok(resume)
}

// ── Journal, rappels, questions ──────────────────────────────────────────────────────────

#[tauri::command]
fn symptomes_de(etat: State<'_, Etat>, personne_id: i64) -> R<Vec<base::Symptome>> {
    base::symptomes(base(&etat)?.as_ref().unwrap(), personne_id)
}

#[tauri::command]
fn ajouter_symptome(etat: State<'_, Etat>, personne_id: i64, symptome: base::Symptome) -> R<i64> {
    base::ajouter_symptome(base(&etat)?.as_ref().unwrap(), personne_id, &symptome)
}

#[tauri::command]
fn rappels_de(etat: State<'_, Etat>, personne_id: Option<i64>) -> R<Vec<base::Rappel>> {
    base::rappels(base(&etat)?.as_ref().unwrap(), personne_id)
}

#[tauri::command]
fn ajouter_rappel(etat: State<'_, Etat>, personne_id: i64, rappel: base::Rappel) -> R<i64> {
    base::ajouter_rappel(base(&etat)?.as_ref().unwrap(), personne_id, &rappel)
}

#[tauri::command]
fn marquer_rappel(etat: State<'_, Etat>, id: i64, fait: bool) -> R<()> {
    base::marquer_rappel(base(&etat)?.as_ref().unwrap(), id, fait)
}

#[tauri::command]
fn questions_de(etat: State<'_, Etat>, personne_id: i64) -> R<Vec<base::Question>> {
    base::questions(base(&etat)?.as_ref().unwrap(), personne_id)
}

#[tauri::command]
fn ajouter_question(etat: State<'_, Etat>, personne_id: i64, texte: String) -> R<i64> {
    base::ajouter_question(base(&etat)?.as_ref().unwrap(), personne_id, &texte)
}

#[tauri::command]
fn marquer_question(etat: State<'_, Etat>, id: i64, posee: bool) -> R<()> {
    base::marquer_question(base(&etat)?.as_ref().unwrap(), id, posee)
}

#[tauri::command]
fn supprimer_ligne(etat: State<'_, Etat>, table: String, id: i64) -> R<()> {
    base::supprimer(base(&etat)?.as_ref().unwrap(), &table, id)
}

/// Reformule des inquietudes ecrites librement en questions pour le medecin. Le modele ne
/// repond PAS aux questions : il les ecrit, l'utilisateur choisit celles qu'il garde.
#[tauri::command]
async fn preparer_questions(app: AppHandle, texte: String) -> R<Vec<String>> {
    if urgence::detecter(&texte) {
        return Err(urgence::MESSAGE.into());
    }
    let v = avec_moteur(&app, move |m| {
        m.json(
            vec![
                moteur::systeme(
                    "Tu aides une personne à préparer sa consultation. À partir de ce qu'elle \
                     écrit, rédige de 3 à 8 questions courtes et claires qu'elle pourra poser à \
                     son médecin. Ne réponds pas aux questions. Ne donne aucun avis médical, \
                     aucun diagnostic, aucun traitement.",
                ),
                moteur::utilisateur(&texte),
            ],
            json!({
                "type": "object",
                "properties": {"questions": {"type": "array", "items": {"type": "string"}, "maxItems": 8}},
                "required": ["questions"]
            }),
            1024,
        )
    })
    .await?;
    Ok(v["questions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|q| q.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default())
}

// ── Questions libres ─────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(tag = "type")]
enum Reponse {
    Urgence {
        texte: &'static str,
    },
    /// `sources` : les fiches verifiees que le modele a lues, affichees sous la reponse.
    Texte {
        texte: String,
        sources: Vec<corpus::Source>,
    },
}

#[tauri::command]
async fn demander(app: AppHandle, question: String, canal: String) -> R<Reponse> {
    // ⛔ Le repere d'urgence passe AVANT le modele, et le modele n'est pas interroge.
    if urgence::detecter(&question) {
        return Ok(Reponse::Urgence {
            texte: urgence::MESSAGE,
        });
    }
    let jeton = emetteur(&app, &canal);
    let (messages, sources) = corpus::preparer(&question);
    let texte = avec_moteur(&app, move |m| m.flux(messages, &jeton)).await?;
    Ok(Reponse::Texte { texte, sources })
}

// ── Sauvegarde ───────────────────────────────────────────────────────────────────────────

#[tauri::command]
async fn exporter_sauvegarde(app: AppHandle, chemin: String, phrase: String) -> R<usize> {
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app.state::<Etat>();
        let g = etat.base.lock().map_err(|e| e.to_string())?;
        let c = g.as_ref().ok_or("Base du foyer indisponible.")?;
        sauvegarde::exporter(c, &PathBuf::from(chemin), &phrase)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restaurer_sauvegarde(app: AppHandle, chemin: String, phrase: String) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let etat = app.state::<Etat>();
        let mut g = etat.base.lock().map_err(|e| e.to_string())?;
        // Fermer la base AVANT de remplacer son fichier, puis la rouvrir quoi qu'il arrive.
        *g = None;
        let r = sauvegarde::restaurer(&PathBuf::from(chemin), &phrase);
        *g = Some(base::ouvrir(&sauvegarde::chemin_base()?)?);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    // ⛔ Garde-fou repris d'Oyant (piege paye trois fois dans le parc) : un binaire compile par
    // `cargo build` seul, sans `npm run tauri build`, n'a pas la fonctionnalite `custom-protocol`
    // et charge l'interface depuis localhost au lieu des fichiers embarques. La fenetre s'ouvre
    // sur « localhost refused to connect » et rien dans la compilation ne le signale.
    #[cfg(not(debug_assertions))]
    if tauri::is_dev() {
        eprintln!("Ce binaire a ete compile sans `custom-protocol` : il chargerait l'interface");
        eprintln!(
            "depuis localhost. Compiler avec `npm run tauri build`, jamais `cargo build` seul."
        );
        std::process::exit(3);
    }
    let connexion = sauvegarde::chemin_base()
        .and_then(|c| base::ouvrir(&c))
        .expect("La base du foyer ne s'ouvre pas");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Etat {
            base: Mutex::new(Some(connexion)),
            moteur: Mutex::new(None),
            telechargement_en_cours: AtomicBool::new(false),
            arret: AtomicBool::new(false),
            moteur_pret: AtomicBool::new(false),
        })
        .invoke_handler(tauri::generate_handler![
            resume,
            accepter_conditions,
            telecharger,
            interrompre,
            corpus_etat,
            corpus_verifier,
            corpus_installer,
            demarrer_moteur,
            personnes,
            enregistrer_personne,
            supprimer_personne,
            documents_de,
            importer_document,
            apercu_document,
            ouvrir_document,
            supprimer_document,
            lire_analyse,
            enregistrer_valeurs,
            valeurs_de,
            supprimer_valeur,
            resumer_document,
            symptomes_de,
            ajouter_symptome,
            rappels_de,
            ajouter_rappel,
            marquer_rappel,
            questions_de,
            ajouter_question,
            marquer_question,
            supprimer_ligne,
            preparer_questions,
            demander,
            exporter_sauvegarde,
            restaurer_sauvegarde
        ])
        .build(tauri::generate_context!())
        .expect("Sauge n'a pas pu demarrer")
        .run(|app, evenement| {
            // ⛔ Sans ceci, le moteur survivait a la fermeture de la fenetre : Tauri termine le
            // processus sans liberer son etat, donc le `Drop` de `Moteur` ne s'executait pas.
            // `try_lock` et pas `lock` : une reponse en cours tient le verrou, et attendre ici
            // bloquerait la fermeture. Sous Windows, l'objet Job couvre ce cas (moteur.rs).
            if let tauri::RunEvent::Exit = evenement {
                if let Ok(mut moteur) = app.state::<Etat>().moteur.try_lock() {
                    moteur.take();
                }
            }
        });
}
