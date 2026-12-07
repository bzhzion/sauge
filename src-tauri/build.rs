//! Derive la version affichee par le binaire, au lieu de la declarer (meme recette qu'Oyant).
//!
//! Convention du parc : **la version vit dans les tags git**, jamais commitee dans le manifeste.
//! `Cargo.toml` reste fige a `0.0.0` et c'est la construction qui tranche :
//! 1. `SAUGE_VERSION` s'il est pose (la CI) ;
//! 2. `git describe` (developpement local, avec `-dirty` si l'arbre est modifie) ;
//! 3. la version du manifeste, hors d'un depot git.

use std::path::Path;
use std::process::Command;

fn main() {
    verifier_le_moteur_embarque();
    tauri_build::build();

    // ⚠️ Sans cela, poser un tag ne rejouerait pas ce script et le binaire garderait l'ancienne
    // version, silencieusement.
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/tags");
    println!("cargo:rerun-if-env-changed=SAUGE_VERSION");

    let version = std::env::var("SAUGE_VERSION")
        .ok()
        .map(|v| nettoyer(&v))
        .filter(|v| !v.is_empty())
        .or_else(version_git)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());

    println!("cargo:rustc-env=SAUGE_VERSION={version}");
}

/// Nomme la cause et le remede quand le moteur embarque manque.
///
/// `src-tauri/moteur/` est ignore par git et produit par un script ; sans lui, `tauri_build`
/// echoue sur un message de glob qui ne dit ni pourquoi ni quoi lancer.
///
/// ⛔ Ne jamais « reparer » ce cas en rendant `bundle.resources` tolerant : l'installateur
/// partirait sans moteur, defaut visible seulement chez celui qui installe.
fn verifier_le_moteur_embarque() {
    println!("cargo:rerun-if-changed=moteur");
    let vide = match std::fs::read_dir(Path::new("moteur")) {
        Ok(mut entrees) => entrees.next().is_none(),
        Err(_) => true,
    };
    if vide {
        panic!(
            "src-tauri/moteur/ est vide ou absent.\n\
             Il est ignore par git et produit par un script. Lancer :\n\
                 python scripts/preparer-moteur.py"
        );
    }
}

fn version_git() -> Option<String> {
    let sortie = Command::new("git")
        .args([
            "describe", "--tags", "--always", "--dirty", "--match", "v[0-9]*",
        ])
        .output()
        .ok()?;
    if !sortie.status.success() {
        return None;
    }
    let propre = nettoyer(&String::from_utf8(sortie.stdout).ok()?);
    (!propre.is_empty()).then_some(propre)
}

fn nettoyer(brut: &str) -> String {
    brut.trim().trim_start_matches('v').to_string()
}
