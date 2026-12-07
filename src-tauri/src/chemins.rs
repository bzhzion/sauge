//! Ou Sauge range ses donnees. Recette d'Oyant (`oyant-desktop/src-tauri/src/chemins.rs`).
//!
//! ⛔ **Profil LOCAL et jamais itinerant sur Windows** : dans un domaine, le profil itinerant
//! est recopie sur le reseau a chaque ouverture de session, et 6 Go de modele le rendraient
//! inutilisable.
//!
//! ⛔ **Jamais le repertoire d'installation**, que la desinstallation emporte : les dossiers
//! de sante du foyer partiraient avec.

use std::path::PathBuf;

/// Identifiant de l'application, celui du manifeste Tauri. Le test
/// `l_identifiant_est_celui_du_manifeste` empeche les deux de diverger.
const IDENTIFIANT: &str = "org.breizhzion.sauge.desktop";

/// Donnees volumineuses et locales : modeles, et plus tard les dossiers du foyer.
pub fn base() -> Result<PathBuf, String> {
    // Pour les tests : un dossier jetable au lieu des vraies donnees du foyer.
    if let Ok(d) = std::env::var("SAUGE_DONNEES") {
        if !d.is_empty() {
            return Ok(PathBuf::from(d));
        }
    }
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA")
            .map_err(|_| "Variable LOCALAPPDATA absente.".to_string())?;
        Ok(PathBuf::from(local).join(IDENTIFIANT))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(xdg("XDG_DATA_HOME", &[".local", "share"])?.join(IDENTIFIANT))
    }
}

/// Reglages et acceptation des conditions : petits fichiers.
pub fn configuration() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        let itinerant =
            std::env::var("APPDATA").map_err(|_| "Variable APPDATA absente.".to_string())?;
        Ok(PathBuf::from(itinerant).join(IDENTIFIANT))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(xdg("XDG_CONFIG_HOME", &[".config"])?.join(IDENTIFIANT))
    }
}

pub fn modeles() -> Result<PathBuf, String> {
    Ok(base()?.join("modeles"))
}

/// Une variable XDG n'est valable que si elle est un chemin absolu (specification XDG) ;
/// sinon, le repli dans le repertoire personnel.
#[cfg(not(target_os = "windows"))]
fn xdg(variable: &str, repli: &[&str]) -> Result<PathBuf, String> {
    if let Ok(valeur) = std::env::var(variable) {
        let chemin = PathBuf::from(valeur);
        if chemin.is_absolute() {
            return Ok(chemin);
        }
    }
    let maison = std::env::var("HOME").map_err(|_| "Variable HOME absente.".to_string())?;
    Ok(repli.iter().fold(PathBuf::from(maison), |c, p| c.join(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_identifiant_est_celui_du_manifeste() {
        let manifeste: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(manifeste["identifier"], IDENTIFIANT);
    }
}
