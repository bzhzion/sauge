//! Acceptation des conditions HAI-DEF de Google AVANT le premier telechargement du modele.
//!
//! Le depot Unsloth n'est pas « gated » : personne d'autre ne fait accepter ces conditions a
//! l'utilisateur. Or elles exigent que les restrictions d'usage soient opposables a chaque
//! utilisateur (§3.1). Analyse dans `docs/sauge.md` du depot admin.

use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::chemins;

/// Version des conditions presentees : changer cette valeur redemande l'acceptation.
pub const VERSION: &str = "hai-def-2024-11-15";

#[derive(Serialize, Deserialize)]
struct Acceptation {
    version: String,
    /// Secondes depuis 1970, UTC.
    le: u64,
}

fn fichier() -> Result<std::path::PathBuf, String> {
    Ok(chemins::configuration()?.join("conditions.json"))
}

pub fn acceptees() -> bool {
    fichier()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Acceptation>(&t).ok())
        .map(|a| a.version == VERSION)
        .unwrap_or(false)
}

pub fn accepter() -> Result<(), String> {
    let f = fichier()?;
    fs::create_dir_all(f.parent().unwrap()).map_err(|e| format!("Configuration : {e}"))?;
    let le = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let texte = serde_json::to_string_pretty(&Acceptation {
        version: VERSION.into(),
        le,
    })
    .map_err(|e| e.to_string())?;
    fs::write(&f, texte).map_err(|e| format!("Configuration : {e}"))?;
    // Relire apres ecriture : un succes d'ecriture ne prouve pas que l'etat est celui voulu.
    if acceptees() {
        Ok(())
    } else {
        Err("L'acceptation n'a pas pu etre enregistree.".into())
    }
}
