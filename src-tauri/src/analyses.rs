//! Normalisation des valeurs lues sur une analyse : du code ordinaire, jamais le modele.
//!
//! Le modele RECOPIE ce qui est imprime (libelle, nombre, unite, bornes du laboratoire). Ici on
//! range : nom canonique, virgule decimale, unite commune pour pouvoir tracer une courbe.
//!
//! ⛔ **Aucun calcul clinique** (debit de filtration renale, score de risque) : ce serait un
//! dispositif medical. Une conversion d'unite n'en est pas un : elle ne change pas
//! l'information, elle l'exprime dans une autre unite.
//! ⛔ **Les bornes viennent du laboratoire**, jamais d'une table de Sauge ni du modele.

use serde::{Deserialize, Serialize};

/// Ce que le modele rend, champ par champ, tel qu'imprime.
#[derive(Deserialize, Debug)]
pub struct Lu {
    pub libelle: String,
    pub valeur: String,
    #[serde(default)]
    pub unite: String,
    /// Valeurs de reference TELLES QU'IMPRIMEES (« 3,9 - 5,5 », « < 1,60 »). Le modele ne
    /// decide pas laquelle est basse ou haute : le 2026-12-07, il a range « < 1,60 » en borne
    /// basse. C'est [`bornes`] qui decoupe.
    #[serde(default)]
    pub reference: Option<String>,
}

/// Decoupe des valeurs de reference imprimees en (basse, haute).
pub fn bornes(reference: &str) -> (Option<f64>, Option<f64>) {
    let r = reference.trim();
    if r.is_empty() {
        return (None, None);
    }
    if r.starts_with(['<', '≤']) || r.to_lowercase().starts_with("inf") {
        return (None, nombre(r));
    }
    if r.starts_with(['>', '≥']) || r.to_lowercase().starts_with("sup") {
        return (nombre(r), None);
    }
    // « 3,9 - 5,5 », « 3,9 à 5,5 », « 3.9-5.5 » : deux nombres separes par un tiret ou « a ».
    let normalise = r.replace(" à ", " - ").replace(" a ", " - ");
    let mut morceaux = normalise.splitn(2, " - ");
    let (a, b) = match (morceaux.next(), morceaux.next()) {
        (Some(a), Some(b)) => (a, b),
        _ => match r.split_once('-') {
            Some((a, b)) if !a.trim().is_empty() => (a, b),
            _ => return (None, None),
        },
    };
    (nombre(a), nombre(b))
}

/// Date imprimee (« 02/11/2026 », « 2/11/26 », « 2026-11-02 ») en `AAAA-MM-JJ`.
/// Ordre francais JOUR/MOIS : le 2026-12-07, le modele a rendu « 2022-02-11 » pour
/// « 02/11/2026 ». `None` si rien ne colle : l'utilisateur saisit la date.
pub fn date_iso(imprimee: &str) -> Option<String> {
    let chiffres: Vec<&str> = imprimee
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    let (j, m, a) = match chiffres.as_slice() {
        [a, m, j, ..] if a.len() == 4 => (*j, *m, *a),
        [j, m, a, ..] => (*j, *m, *a),
        _ => return None,
    };
    let (j, m): (u32, u32) = (j.parse().ok()?, m.parse().ok()?);
    let a: u32 = match a.len() {
        4 => a.parse().ok()?,
        2 => 2000 + a.parse::<u32>().ok()?,
        _ => return None,
    };
    let d = format!("{a:04}-{m:02}-{j:02}");
    crate::base::date_valide(&d).then_some(d)
}

#[derive(Serialize, Debug, Clone)]
pub struct Proposee {
    pub code: String,
    pub libelle: String,
    pub valeur: Option<f64>,
    pub unite: String,
    pub ref_basse: Option<f64>,
    pub ref_haute: Option<f64>,
    /// Le libelle a ete reconnu dans le dictionnaire : courbe possible avec les autres dates.
    pub reconnu: bool,
    /// Ce que le modele a lu, pour que l'utilisateur compare avec le document.
    pub lu: String,
}

struct Analyse {
    code: &'static str,
    nom: &'static str,
    alias: &'static [&'static str],
    unite: &'static str,
    /// Autres ecritures de la MEME unite (facteur 1), qui rejoignent la meme courbe.
    synonymes: &'static [&'static str],
}

/// ⛔ Sauge ne convertit AUCUNE unite. La valeur, l'unite et les references restent celles
/// imprimees par le laboratoire, car la fiche est montree au medecin : une valeur convertie
/// (5,8 mmol/L affiche « 1,045 g/L ») n'est sur aucun papier. Une autre unite donne une courbe
/// a part. Decide le 2026-12-07 apres le premier parcours reel de l'interface.
const ANALYSES: &[Analyse] = &[
    Analyse {
        code: "hba1c",
        nom: "Hémoglobine glyquée (HbA1c)",
        alias: &["hba1c", "hemoglobine glyquee", "hb a1c", "glycohemoglobine"],
        unite: "%",
        synonymes: &[],
    },
    Analyse {
        code: "glycemie",
        nom: "Glycémie à jeun",
        alias: &["glycemie", "glucose"],
        unite: "g/L",
        synonymes: &[],
    },
    Analyse {
        code: "cholesterol_total",
        nom: "Cholestérol total",
        alias: &["cholesterol total", "cholesterol"],
        unite: "g/L",
        synonymes: &[],
    },
    Analyse {
        code: "ldl",
        nom: "Cholestérol LDL",
        alias: &["ldl"],
        unite: "g/L",
        synonymes: &[],
    },
    Analyse {
        code: "hdl",
        nom: "Cholestérol HDL",
        alias: &["hdl"],
        unite: "g/L",
        synonymes: &[],
    },
    Analyse {
        code: "triglycerides",
        nom: "Triglycérides",
        alias: &["triglycerides", "triglyceride"],
        unite: "g/L",
        synonymes: &[],
    },
    Analyse {
        code: "creatinine",
        nom: "Créatinine",
        alias: &["creatinine", "creatininemie"],
        unite: "µmol/L",
        synonymes: &[],
    },
    Analyse {
        code: "hemoglobine",
        nom: "Hémoglobine",
        alias: &["hemoglobine"],
        unite: "g/dL",
        synonymes: &[],
    },
    Analyse {
        code: "leucocytes",
        nom: "Leucocytes",
        alias: &["leucocytes", "globules blancs"],
        unite: "G/L",
        synonymes: &["giga/l", "10^9/l"],
    },
    Analyse {
        code: "plaquettes",
        nom: "Plaquettes",
        alias: &["plaquettes"],
        unite: "G/L",
        synonymes: &["giga/l", "10^9/l"],
    },
    Analyse {
        code: "ferritine",
        nom: "Ferritine",
        alias: &["ferritine"],
        unite: "µg/L",
        synonymes: &["ng/ml"],
    },
    Analyse {
        code: "tsh",
        nom: "TSH",
        alias: &["tsh", "thyreostimuline"],
        unite: "mUI/L",
        synonymes: &["µui/ml", "uui/ml", "mui/l"],
    },
    Analyse {
        code: "vitamine_d",
        nom: "Vitamine D (25-OH)",
        alias: &["vitamine d", "25 oh", "25-oh", "25(oh)"],
        unite: "ng/mL",
        synonymes: &[],
    },
    Analyse {
        code: "crp",
        nom: "Protéine C réactive (CRP)",
        alias: &["crp", "proteine c reactive"],
        unite: "mg/L",
        synonymes: &[],
    },
    Analyse {
        code: "alat",
        nom: "ALAT (TGP)",
        alias: &["alat", "tgp", "alanine"],
        unite: "UI/L",
        synonymes: &["u/l"],
    },
    Analyse {
        code: "asat",
        nom: "ASAT (TGO)",
        alias: &["asat", "tgo", "aspartate"],
        unite: "UI/L",
        synonymes: &["u/l"],
    },
    Analyse {
        code: "sodium",
        nom: "Sodium",
        alias: &["sodium", "natremie"],
        unite: "mmol/L",
        synonymes: &["meq/l"],
    },
    Analyse {
        code: "potassium",
        nom: "Potassium",
        alias: &["potassium", "kaliemie"],
        unite: "mmol/L",
        synonymes: &["meq/l"],
    },
];

/// Minuscules, sans accents, espaces simples.
fn simplifier(t: &str) -> String {
    let t: String = t
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'μ' => 'µ',
            autre => autre,
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// « 5,4 », « 5.4 », « < 0,5 » (on garde 0,5), « 1 234 » : on lit le premier nombre.
pub fn nombre(t: &str) -> Option<f64> {
    let t = t.replace(['\u{a0}', '\u{202f}'], " ");
    let mut s = String::new();
    let mut commence = false;
    for c in t.chars() {
        if c.is_ascii_digit() {
            s.push(c);
            commence = true;
        } else if (c == ',' || c == '.') && commence && !s.contains('.') {
            s.push('.');
        } else if c == ' ' && commence {
            // Separateur de milliers : « 1 234 ». On continue seulement si un chiffre suit.
            continue;
        } else if c == '-' && !commence {
            s.push('-');
        } else if commence {
            break;
        }
    }
    s.trim_end_matches('.').parse().ok()
}

fn trouver(libelle: &str) -> Option<&'static Analyse> {
    let l = simplifier(libelle);
    // Le plus long alias d'abord : « cholesterol ldl » doit donner LDL, pas le total.
    let mut candidats: Vec<(&Analyse, usize)> = ANALYSES
        .iter()
        .filter_map(|a| {
            a.alias
                .iter()
                .filter(|al| l.contains(*al))
                .map(|al| al.len())
                .max()
                .map(|n| (a, n))
        })
        .collect();
    // LDL et HDL passent avant « cholesterol » meme si l'alias est plus court.
    candidats.sort_by_key(|(a, n)| {
        let prioritaire = matches!(a.code, "ldl" | "hdl");
        (std::cmp::Reverse(prioritaire), std::cmp::Reverse(*n))
    });
    candidats.first().map(|(a, _)| *a)
}

fn cle_unite(unite: &str) -> String {
    simplifier(unite).replace(' ', "")
}

/// Vrai si l'unite imprimee est l'unite de reference de l'analyse, ou l'un de ses synonymes.
fn meme_unite(a: &Analyse, unite: &str) -> bool {
    let u = cle_unite(unite);
    u.is_empty() || u == cle_unite(a.unite) || a.synonymes.contains(&u.as_str())
}

pub fn normaliser(lu: &Lu) -> Proposee {
    let valeur = nombre(&lu.valeur);
    let (rb, rh) = bornes(lu.reference.as_deref().unwrap_or(""));
    let trace = format!(
        "{} : {} {} (réf. {})",
        lu.libelle,
        lu.valeur,
        lu.unite,
        lu.reference
            .as_deref()
            .filter(|r| !r.is_empty())
            .unwrap_or("non imprimée")
    );

    match trouver(&lu.libelle) {
        // Analyse connue : nom canonique, mais valeur, unite et references telles qu'imprimees.
        // Une autre unite prend un code distinct pour ne pas melanger les courbes.
        Some(a) => Proposee {
            code: if meme_unite(a, &lu.unite) {
                a.code.into()
            } else {
                format!("{}:{}", a.code, cle_unite(&lu.unite))
            },
            libelle: a.nom.into(),
            valeur,
            unite: if lu.unite.trim().is_empty() {
                a.unite.into()
            } else {
                lu.unite.trim().into()
            },
            ref_basse: rb,
            ref_haute: rh,
            reconnu: true,
            lu: trace,
        },
        None => Proposee {
            code: format!("autre:{}", simplifier(&lu.libelle)),
            libelle: lu.libelle.trim().into(),
            valeur,
            unite: lu.unite.trim().into(),
            ref_basse: rb,
            ref_haute: rh,
            reconnu: false,
            lu: trace,
        },
    }
}

/// Schema JSON impose au modele : il ne peut rendre que ces champs, en texte, tels qu'imprimes.
pub fn schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "properties": {
            "date_imprimee": {"type": "string"},
            "resultats": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "libelle": {"type": "string"},
                        "valeur": {"type": "string"},
                        "unite": {"type": "string"},
                        "reference": {"type": "string"}
                    },
                    "required": ["libelle", "valeur", "unite", "reference"]
                }
            }
        },
        "required": ["resultats"]
    })
}

pub const CONSIGNE: &str = "Tu recopies les résultats d'une analyse de biologie médicale, \
caractère par caractère, sans rien transformer. Pour chaque ligne de résultat, recopie le \
libellé, la valeur, l'unité, et les valeurs de référence exactement comme elles sont imprimées \
(par exemple « 3,9 - 5,5 » ou « < 1,60 »). Si aucune valeur de référence n'est imprimée, \
laisse le champ vide. Recopie la date du prélèvement exactement comme elle est imprimée, sans \
la reformuler. N'invente rien. N'interprète rien. Ne commente rien.";

#[derive(Deserialize, Debug)]
pub struct Lecture {
    #[serde(default)]
    pub date_imprimee: Option<String>,
    pub resultats: Vec<Lu>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lu(l: &str, v: &str, u: &str) -> Lu {
        Lu {
            libelle: l.into(),
            valeur: v.into(),
            unite: u.into(),
            reference: None,
        }
    }

    #[test]
    fn decoupe_les_valeurs_de_reference_imprimees() {
        assert_eq!(bornes("3,9 - 5,5"), (Some(3.9), Some(5.5)));
        assert_eq!(bornes("3.9-5.5"), (Some(3.9), Some(5.5)));
        assert_eq!(bornes("15 à 150"), (Some(15.0), Some(150.0)));
        // Le cas lu de travers par le modele le 2026-12-07 : une borne HAUTE.
        assert_eq!(bornes("< 1,60"), (None, Some(1.6)));
        assert_eq!(bornes("> 0,40"), (Some(0.4), None));
        assert_eq!(bornes("Inférieur à 5"), (None, Some(5.0)));
        assert_eq!(bornes(""), (None, None));
    }

    #[test]
    fn lit_une_date_dans_l_ordre_francais() {
        // Le cas lu de travers par le modele le 2026-12-07.
        assert_eq!(date_iso("02/11/2026").as_deref(), Some("2026-11-02"));
        assert_eq!(
            date_iso("Prélevé le 2/11/26 à 08h10").as_deref(),
            Some("2026-11-02")
        );
        assert_eq!(date_iso("2026-11-02").as_deref(), Some("2026-11-02"));
        assert_eq!(date_iso("13/13/2026"), None);
        assert_eq!(date_iso(""), None);
    }

    #[test]
    fn lit_les_nombres_a_la_francaise() {
        assert_eq!(nombre("5,4"), Some(5.4));
        assert_eq!(nombre("< 0,5"), Some(0.5));
        assert_eq!(nombre("1 234"), Some(1234.0));
        assert_eq!(nombre("252 000"), Some(252000.0));
        assert_eq!(nombre("négatif"), None);
    }

    #[test]
    fn garde_la_valeur_imprimee_sans_convertir() {
        // Le cas vu le 2026-12-07 : 5,8 mmol/L s'affichait « 1,045 g/L ».
        let mut l = lu("Glucose à jeun", "5,8", "mmol/L");
        l.reference = Some("3,9 - 5,5".into());
        let p = normaliser(&l);
        assert_eq!(p.valeur, Some(5.8));
        assert_eq!(p.unite, "mmol/L");
        assert_eq!((p.ref_basse, p.ref_haute), (Some(3.9), Some(5.5)));
        // Autre unite que celle de reference : courbe a part, jamais melangee.
        assert_ne!(p.code, "glycemie");
        assert_eq!(normaliser(&lu("Glycémie", "1,05", "g/L")).code, "glycemie");
    }

    #[test]
    fn un_synonyme_d_unite_rejoint_la_meme_courbe() {
        let p = normaliser(&lu("TSH", "2,31", "µUI/mL"));
        assert_eq!(p.code, "tsh");
        assert_eq!(p.unite, "µUI/mL");
    }

    #[test]
    fn ldl_n_est_pas_le_cholesterol_total() {
        assert_eq!(
            normaliser(&lu("Cholestérol LDL calculé", "1,2", "g/L")).code,
            "ldl"
        );
        assert_eq!(
            normaliser(&lu("Cholestérol total", "2,1", "g/L")).code,
            "cholesterol_total"
        );
    }

    #[test]
    fn une_analyse_inconnue_garde_son_libelle() {
        let p = normaliser(&lu("Procalcitonine", "0,05", "ng/mL"));
        assert!(!p.reconnu);
        assert_eq!(p.valeur, Some(0.05));
        assert!(p.code.starts_with("autre:"));
    }
}
