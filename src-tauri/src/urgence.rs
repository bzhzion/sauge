//! Repere des mots d'urgence AVANT d'interroger le modele.
//!
//! ⚠️ C'est du code ordinaire et non le modele : une liste se relit, se teste et ne se trompe
//! pas differemment d'une fois sur l'autre. Elle ne pretend pas tout reconnaitre ; elle evite
//! qu'une urgence evidente attende une reponse de plusieurs dizaines de secondes.

const MOTS: &[&str] = &[
    "douleur thoracique",
    "douleur dans la poitrine",
    "mal a la poitrine",
    "ne respire plus",
    "n'arrive plus a respirer",
    "etouffe",
    "inconscient",
    "ne se reveille pas",
    "convulsion",
    "avc",
    "visage paralyse",
    "bouche de travers",
    "hemorragie",
    "saigne beaucoup",
    "overdose",
    "surdose",
    "suicide",
    "me tuer",
    "en finir",
    "avale un produit",
    "intoxication",
];

pub const MESSAGE: &str = "Ce que vous décrivez peut être une urgence. Appelez le 15 (SAMU) \
ou le 112 maintenant. Pour une détresse suicidaire, appelez le 3114, à toute heure. Sauge ne \
remplace pas les secours.";

/// Minuscules et sans accents, pour que « Hémorragie » et « hemorragie » se valent.
fn normaliser(texte: &str) -> String {
    texte
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' => '\'',
            autre => autre,
        })
        .collect()
}

/// Un mot court comme « avc » ne doit pas matcher l'interieur d'un autre mot.
pub fn detecter(question: &str) -> bool {
    let texte = format!(" {} ", normaliser(question));
    let texte: String = texte
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    MOTS.iter().any(|m| texte.contains(&format!(" {m} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_une_urgence_avec_accents_et_majuscules() {
        assert!(detecter("Mon père a une DOULEUR THORACIQUE depuis 10 min"));
        assert!(detecter("Hémorragie après la chute"));
        assert!(detecter("je crois qu'il fait un AVC."));
    }

    #[test]
    fn ne_crie_pas_au_loup() {
        assert!(!detecter("Que veut dire HbA1c sur mon analyse ?"));
        assert!(!detecter("Ma fille a de la fièvre à 38"));
        // « avc » au milieu d'un mot ne compte pas.
        assert!(!detecter("bravcoeur"));
    }
}
