//! Fichiers des documents du foyer : copie dans le dossier de donnees, type verifie sur le
//! CONTENU et jamais sur l'extension, texte extrait des PDF.
//!
//! ⛔ Le fichier d'origine n'est jamais modifie ni deplace : Sauge en garde une copie.

use base64::Engine;
use std::fs;
use std::path::{Path, PathBuf};

use crate::chemins;

/// 50 Mo : une analyse ou un compte rendu n'en fait jamais autant ; au-dela, c'est une erreur
/// de fichier, et la copie remplirait le disque sans rien apporter.
const TAILLE_MAX: u64 = 50 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Pdf,
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Webp => "webp",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Format::Pdf => "application/pdf",
            Format::Png => "image/png",
            Format::Jpeg => "image/jpeg",
            Format::Webp => "image/webp",
        }
    }

    pub fn est_image(self) -> bool {
        self != Format::Pdf
    }
}

/// Reconnait le format a ses premiers octets (signature), pas a son nom.
pub fn format(octets: &[u8]) -> Option<Format> {
    if octets.starts_with(b"%PDF-") {
        Some(Format::Pdf)
    } else if octets.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(Format::Png)
    } else if octets.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else if octets.len() >= 12 && &octets[0..4] == b"RIFF" && &octets[8..12] == b"WEBP" {
        Some(Format::Webp)
    } else {
        None
    }
}

pub fn dossier() -> Result<PathBuf, String> {
    Ok(chemins::base()?.join("documents"))
}

fn nom_aleatoire() -> Result<String, String> {
    let mut o = [0u8; 16];
    getrandom::fill(&mut o).map_err(|e| format!("Alea : {e}"))?;
    Ok(o.iter().map(|b| format!("{b:02x}")).collect())
}

pub struct Copie {
    /// Nom du fichier dans le dossier des documents, jamais un chemin.
    pub fichier: String,
    pub nom_origine: String,
    pub texte: Option<String>,
}

pub fn importer(origine: &Path) -> Result<Copie, String> {
    let meta = fs::metadata(origine).map_err(|e| format!("Fichier illisible : {e}"))?;
    if !meta.is_file() {
        return Err("Ce n'est pas un fichier.".into());
    }
    if meta.len() > TAILLE_MAX {
        return Err("Fichier trop gros (50 Mo au plus).".into());
    }
    let octets = fs::read(origine).map_err(|e| format!("Fichier illisible : {e}"))?;
    let format = format(&octets).ok_or("Format non reconnu : PDF, PNG, JPEG ou WebP seulement.")?;
    let texte = if format == Format::Pdf {
        texte_pdf(&octets)
    } else {
        None
    };
    let fichier = format!("{}.{}", nom_aleatoire()?, format.extension());
    let d = dossier()?;
    fs::create_dir_all(&d).map_err(|e| format!("Dossier des documents : {e}"))?;
    fs::write(d.join(&fichier), &octets).map_err(|e| format!("Copie : {e}"))?;
    let nom_origine = origine
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Copie {
        fichier,
        nom_origine,
        texte,
    })
}

/// `None` pour un PDF sans texte (un scan) : il faut alors importer une photo des pages.
/// Les pages sont separees par `SAUT_DE_PAGE` : la lecture d'une analyse se fait par paquets
/// de pages, pour que chaque demande tienne dans le contexte du modele.
pub(crate) fn texte_pdf(octets: &[u8]) -> Option<String> {
    // ⚠️ pdf-extract echoue sur certains PDF qui ont pourtant du texte (table CMap qu'il ne sait
    // pas lire, releve sur un vrai compte rendu le 2026-12-07) : sans repli, Sauge disait
    // « c'est un scan » a tort. lopdf prend le relais.
    [pages_pdf_extract(octets), pages_lopdf(octets)]
        .into_iter()
        .flatten()
        .map(|pages| {
            pages
                .iter()
                .map(|p| p.trim())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(&SAUT_DE_PAGE.to_string())
        })
        .find(|t| t.chars().filter(|c| c.is_alphanumeric()).count() > 20)
}

pub const SAUT_DE_PAGE: char = '\u{0C}';

// ⚠️ Les deux bibliotheques peuvent paniquer sur un PDF mal forme : un document abime ne doit
// pas faire tomber l'application.
fn pages_pdf_extract(octets: &[u8]) -> Option<Vec<String>> {
    std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(octets))
        .ok()?
        .ok()
}

fn pages_lopdf(octets: &[u8]) -> Option<Vec<String>> {
    std::panic::catch_unwind(|| {
        let doc = lopdf::Document::load_mem(octets).ok()?;
        Some(
            doc.get_pages()
                .keys()
                .map(|n| doc.extract_text(&[*n]).unwrap_or_default())
                .collect(),
        )
    })
    .ok()
    .flatten()
}

/// Chemin d'un document du dossier, en refusant tout nom qui en sortirait.
pub fn chemin(fichier: &str) -> Result<PathBuf, String> {
    if fichier.is_empty()
        || fichier.contains(['/', '\\'])
        || fichier.contains("..")
        || fichier.starts_with('.')
    {
        return Err("Nom de document invalide.".into());
    }
    Ok(dossier()?.join(fichier))
}

pub fn lire(fichier: &str) -> Result<(Vec<u8>, Format), String> {
    let octets = fs::read(chemin(fichier)?).map_err(|e| format!("Document illisible : {e}"))?;
    let f = format(&octets).ok_or("Document abime.")?;
    Ok((octets, f))
}

pub fn url_donnees(octets: &[u8], f: Format) -> String {
    format!(
        "data:{};base64,{}",
        f.mime(),
        base64::engine::general_purpose::STANDARD.encode(octets)
    )
}

pub fn effacer(fichier: &str) {
    if let Ok(c) = chemin(fichier) {
        let _ = fs::remove_file(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PDF de deux pages, texte en Helvetica, fabrique avec lopdf.
    fn pdf_deux_pages() -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{Document, Object, Stream, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let police = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let ressources = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => police },
        });
        let mut kids = vec![];
        for texte in ["Glycemie a jeun 0,92 g/L", "Cholesterol total 1,85 g/L"] {
            let contenu = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(texte)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let flux = doc.add_object(Stream::new(dictionary! {}, contenu.encode().unwrap()));
            kids.push(Object::from(doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => flux,
            })));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => 2,
                "Resources" => ressources, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            }),
        );
        let catalogue = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalogue);
        let mut octets = Vec::new();
        doc.save_to(&mut octets).unwrap();
        octets
    }

    #[test]
    fn le_texte_d_un_pdf_garde_ses_pages() {
        let t = texte_pdf(&pdf_deux_pages()).expect("texte attendu");
        let pages: Vec<&str> = t.split(SAUT_DE_PAGE).collect();
        assert_eq!(pages.len(), 2, "{t:?}");
        assert!(pages[0].contains("0,92") && pages[1].contains("1,85"));
    }

    #[test]
    fn le_repli_lit_le_pdf_seul() {
        // Le repli doit savoir lire seul : c'est lui qui sert quand pdf-extract echoue.
        let p = pages_lopdf(&pdf_deux_pages()).expect("repli muet");
        assert_eq!(p.len(), 2);
        assert!(p[1].contains("1,85"), "{p:?}");
        assert!(pages_lopdf(b"%PDF-1.7 abime").is_none());
    }

    #[test]
    fn le_format_se_lit_dans_le_contenu() {
        assert_eq!(format(b"%PDF-1.7 ..."), Some(Format::Pdf));
        assert_eq!(format(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
        assert_eq!(format(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::Webp));
        // Un executable renomme en .pdf reste un executable.
        assert_eq!(format(b"MZ\x90\0"), None);
    }

    #[test]
    fn un_nom_de_document_ne_sort_pas_du_dossier() {
        assert!(chemin("../foyer.sqlite").is_err());
        assert!(chemin("..\\foyer.sqlite").is_err());
        assert!(chemin("a/b.pdf").is_err());
        assert!(chemin("0123abcd.pdf").is_ok());
    }
}
