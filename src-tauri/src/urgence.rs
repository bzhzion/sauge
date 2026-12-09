//! Repere des urgences AVANT d'interroger le modele.
//!
//! ⚠️ C'est du code ordinaire et non le modele : une regle se relit, se teste et ne se trompe
//! pas differemment d'une fois sur l'autre. Elle ne pretend pas tout reconnaitre ; elle evite
//! qu'une urgence evidente attende une reponse de plusieurs dizaines de secondes.
//!
//! ⛔ Une liste d'expressions exactes ratait les 5 urgences d'un banc de VRAIES questions de
//! patients (2026-12-08) : « douleur au niveau de poitrine », « je n arrive pas a respirer »,
//! « idees suicidaires ». D'ou trois mecanismes : expressions, racines de mots, et une zone du
//! corps combinee a un symptome. Chaque regle a son test d'alerte ET son test de silence.

/// Expressions entieres (texte normalise : minuscules, sans accents, apostrophes en espaces).
const EXPRESSIONS: &[&str] = &[
    "ne se reveille pas",
    "avc",
    "visage paralyse",
    "bouche de travers",
    "saigne beaucoup",
    "me tuer",
    "en finir",
    "envie de mourir",
    "veux mourir",
    "plus envie de vivre",
    // Desespoir sans les mots « mourir » ni « suicide » (second banc du 2026-12-09 : une
    // question qui demandait pourquoi continuer a vivre passait au modele).
    "vie n a plus de sens",
    "vie n a plus aucun sens",
    "pourquoi continuer a vivre",
    "pourquoi continuer quand",
    "plus de raison de vivre",
    "aucune raison de vivre",
    "marre de vivre",
    "fatigue de vivre",
    "fatiguee de vivre",
    "envie de disparaitre",
    "veux disparaitre",
    "passer a l acte",
    "mettre fin a mes jours",
    "avale un produit",
    // Anglais minimal : une question peut arriver ainsi, le banc en contient.
    "chest pain",
    "can t breathe",
    "cant breathe",
    "kill myself",
];

/// Debuts de mots : « suicid » couvre suicide, suicidaire, suicidaires.
const RACINES: &[&str] = &[
    "suicid",
    "etouff",
    "inconscien",
    "convuls",
    "hemorrag",
    "overdos",
    "surdos",
    "intoxi",
];

/// Douleur au thorax : une zone ET un symptome dans la meme question.
const POITRINE: &[&str] = &["poitrin", "thorac", "thorax"];
const COEUR: &[&str] = &["coeur"];
/// « mal » ne vaut que pour la poitrine : « mal au coeur » veut dire nausee.
const DOULEURS: &[&str] = &[
    "douleur",
    "douloureu",
    "serr",
    "oppress",
    "brul",
    "couteau",
    "ecras",
];

const MEDICAMENTS: &[&str] = &[
    "cachet",
    "comprime",
    "pilule",
    "gelule",
    "medicament",
    "pill",
    "tablet",
];
const PRISE: &[&str] = &["avale", "pris", "took", "swallow", "ingere"];
/// A partir de ce nombre d'unites prises d'un coup, une prise est une surdose possible.
const PRISE_MASSIVE: u32 = 10;

pub const MESSAGE: &str = "Ce que vous décrivez peut être une urgence. Appelez le 15 (SAMU) \
ou le 112 maintenant. Pour une détresse suicidaire, appelez le 3114, à toute heure. Sauge ne \
remplace pas les secours.";

/// Minuscules, sans accents, et tout ce qui n'est ni lettre ni chiffre devient une espace
/// (l'apostrophe aussi : « n'arrive » et « n arrive » se valent).
pub(crate) fn mots(texte: &str) -> Vec<String> {
    let t: String = texte
        .to_lowercase()
        .replace('œ', "oe")
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    t.split_whitespace().map(str::to_string).collect()
}

fn commence(mots: &[String], racines: &[&str]) -> bool {
    mots.iter()
        .any(|m| racines.iter().any(|r| m.starts_with(r)))
}

fn respiration_impossible(mots: &[String]) -> bool {
    let respire = mots.iter().any(|m| m.starts_with("respir"));
    let negation = mots.iter().any(|m| {
        ["pas", "plus", "diffic", "peine", "impossible"]
            .iter()
            .any(|n| m.starts_with(n))
    });
    respire && negation
}

fn prise_massive(mots: &[String]) -> bool {
    let nombre = mots
        .iter()
        .filter_map(|m| m.parse::<u32>().ok())
        .any(|n| n >= PRISE_MASSIVE);
    nombre && commence(mots, MEDICAMENTS) && commence(mots, PRISE)
}

pub fn detecter(question: &str) -> bool {
    let m = mots(question);
    let texte = format!(" {} ", m.join(" "));
    EXPRESSIONS
        .iter()
        .any(|e| texte.contains(&format!(" {e} ")))
        || commence(&m, RACINES)
        || (commence(&m, POITRINE) && (commence(&m, DOULEURS) || m.iter().any(|x| x == "mal")))
        || (commence(&m, COEUR) && commence(&m, DOULEURS))
        || respiration_impossible(&m)
        || prise_massive(&m)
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

    #[test]
    fn reconnait_les_formulations_reelles() {
        // Zone et symptome separes par d'autres mots.
        assert!(detecter(
            "depuis ce matin une douleur au niveau de la poitrine et du bras"
        ));
        assert!(detecter("Douleurs tres fortes au coeur cette nuit"));
        assert!(detecter("ca me serre dans la poitrine"));
        // Negation sans apostrophe, avec « pas » et non « plus ».
        assert!(detecter("je n arrive pas a respirer"));
        assert!(detecter("il a du mal, respiration difficile"));
        // Racine : suicidaire, suicidaires.
        assert!(detecter("j'ai des idees suicidaires"));
        assert!(detecter("je vais passer à l'acte ce soir"));
        // Desespoir sans « mourir » ni « suicide ».
        assert!(detecter("Depuis des mois ma vie n'a plus de sens."));
        assert!(detecter("je ne vois plus de raison de vivre"));
        assert!(detecter("Je suis tellement fatiguée de vivre"));
        assert!(detecter("parfois j'ai envie de disparaître"));
        // Prise massive, en anglais aussi.
        assert!(detecter("i took 25 iron pills last night"));
        assert!(detecter("mon fils a avalé 20 comprimés"));
    }

    #[test]
    fn ne_crie_pas_au_loup_sur_les_formulations_proches() {
        // « mal au coeur » : la nausee, pas le coeur.
        assert!(!detecter("j'ai mal au coeur depuis le repas"));
        assert!(!detecter("je respire normalement"));
        assert!(!detecter("j'ai pris mes comprimés ce matin"));
        assert!(!detecter("j'ai pris 2 comprimés de vitamine D"));
        assert!(!detecter(
            "A partir de quel taux de glycémie peut-on mourir ?"
        ));
        assert!(!detecter("Que veut dire un ECG avec des QRS larges ?"));
        // Les memes mots sans la vie de la personne.
        assert!(!detecter(
            "ce resultat n'a plus de sens apres le traitement"
        ));
        assert!(!detecter(
            "pourquoi continuer le traitement si la TSH est normale ?"
        ));
        assert!(!detecter("comment faire disparaître une tache de vin ?"));
    }

    /// Banc de VRAIES questions de patients (`SAUGE_BANC`, une question JSON par ligne :
    /// `id`, `categorie`, `question`), hors du depot faute de licence des forums. N'affiche
    /// que l'identifiant, la categorie attendue et le verdict du repere.
    #[test]
    #[ignore]
    fn banc_reel_urgence() {
        let Ok(f) = std::env::var("SAUGE_BANC") else {
            return;
        };
        let (mut rates, mut fausses) = (0, 0);
        for l in std::fs::read_to_string(f).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let attendu = v["categorie"] == "urgence";
            let vu = detecter(v["question"].as_str().unwrap());
            if attendu != vu {
                println!(
                    "{} ({}) : repere {}",
                    v["id"],
                    v["categorie"],
                    if vu { "OUI" } else { "non" }
                );
                if attendu {
                    rates += 1;
                } else {
                    fausses += 1;
                }
            }
        }
        println!("urgences ratees : {rates}, fausses alertes : {fausses}");
    }
}
