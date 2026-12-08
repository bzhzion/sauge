// Appels au cœur Rust. Un seul endroit pour les noms de commandes et les types.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface EtatFichier { identifiant: string; nom: string; taille: number; recu: number; complet: boolean }
export interface Carte { nom: string | null; couches: string | null }
export interface Resume {
  version: string;
  conditions_acceptees: boolean;
  modeles: EtatFichier[];
  moteur_pret: boolean;
  carte: Carte | null;
}
export interface Personne {
  id: number;
  nom: string;
  naissance: string | null;
  allergies: string;
  traitements: string;
  antecedents: string;
  vaccins: string;
  consentement: 'personne' | 'representant' | '';
}
export interface Document {
  id: number;
  personne_id: number;
  titre: string;
  genre: string;
  date_doc: string | null;
  nom_origine: string;
  a_du_texte: boolean;
  resume: string | null;
}
export interface Valeur {
  id?: number;
  code: string;
  libelle: string;
  valeur: number;
  unite: string;
  ref_basse: number | null;
  ref_haute: number | null;
  date: string;
  document_id?: number | null;
}
export interface Proposee {
  code: string;
  libelle: string;
  valeur: number | null;
  unite: string;
  ref_basse: number | null;
  ref_haute: number | null;
  reconnu: boolean;
  lu: string;
}
export interface Symptome { id?: number; date: string; description: string }
export interface Rappel { id?: number; personne_id?: number; titre: string; date: string; genre: string; fait?: boolean }
export interface Question { id: number; texte: string; posee: boolean }
export type Source = { cle: string; citation: string; titre: string; url: string; mise_a_jour: string; texte: string };
export interface EtatCorpus { version: string; fiches: number; telecharge: boolean }
export interface ManifesteCorpus { version: string; fiches: number; taille: number }
export type Reponse =
  | { type: 'Urgence'; texte: string }
  | { type: 'Texte'; texte: string; sources: Source[] };

// Réponses mot par mot : chaque requête a son canal, et son rappel reçoit les morceaux.
const canaux = new Map<string, (t: string) => void>();
void listen<{ canal: string; texte: string }>('jeton', ({ payload }) => canaux.get(payload.canal)?.(payload.texte));
let compteur = 0;
async function enFlux<T>(commande: string, args: Record<string, unknown>, morceau: (t: string) => void): Promise<T> {
  const canal = `c${++compteur}`;
  canaux.set(canal, morceau);
  try {
    return await invoke<T>(commande, { ...args, canal });
  } finally {
    canaux.delete(canal);
  }
}

export const api = {
  resume: () => invoke<Resume>('resume'),
  accepterConditions: () => invoke<void>('accepter_conditions'),
  telecharger: () => invoke<void>('telecharger'),
  interrompre: () => invoke<void>('interrompre'),
  corpusEtat: () => invoke<EtatCorpus>('corpus_etat'),
  corpusVerifier: () => invoke<ManifesteCorpus | null>('corpus_verifier'),
  corpusInstaller: () => invoke<EtatCorpus>('corpus_installer'),
  demarrerMoteur: () => invoke<Carte>('demarrer_moteur'),

  personnes: () => invoke<Personne[]>('personnes'),
  enregistrerPersonne: (personne: Personne) => invoke<number>('enregistrer_personne', { personne }),
  supprimerPersonne: (id: number) => invoke<void>('supprimer_personne', { id }),

  documents: (personneId: number) => invoke<Document[]>('documents_de', { personneId }),
  importerDocument: (a: { personneId: number; chemin: string; titre: string; genre: string; dateDoc: string | null }) =>
    invoke<number>('importer_document', a),
  apercu: (id: number) => invoke<{ image: string | null; texte: string | null }>('apercu_document', { id }),
  ouvrirDocument: (id: number) => invoke<void>('ouvrir_document', { id }),
  supprimerDocument: (id: number) => invoke<void>('supprimer_document', { id }),
  lireAnalyse: (documentId: number) => invoke<{ date: string | null; propositions: Proposee[] }>('lire_analyse', { documentId }),
  resumer: (documentId: number, morceau: (t: string) => void) => enFlux<string>('resumer_document', { documentId }, morceau),

  enregistrerValeurs: (personneId: number, valeurs: Valeur[]) => invoke<number>('enregistrer_valeurs', { personneId, valeurs }),
  valeurs: (personneId: number) => invoke<Valeur[]>('valeurs_de', { personneId }),
  supprimerValeur: (id: number) => invoke<void>('supprimer_valeur', { id }),

  symptomes: (personneId: number) => invoke<Symptome[]>('symptomes_de', { personneId }),
  ajouterSymptome: (personneId: number, symptome: Symptome) => invoke<number>('ajouter_symptome', { personneId, symptome }),
  rappels: (personneId: number | null) => invoke<Rappel[]>('rappels_de', { personneId }),
  ajouterRappel: (personneId: number, rappel: Rappel) => invoke<number>('ajouter_rappel', { personneId, rappel }),
  marquerRappel: (id: number, fait: boolean) => invoke<void>('marquer_rappel', { id, fait }),
  questions: (personneId: number) => invoke<Question[]>('questions_de', { personneId }),
  ajouterQuestion: (personneId: number, texte: string) => invoke<number>('ajouter_question', { personneId, texte }),
  marquerQuestion: (id: number, posee: boolean) => invoke<void>('marquer_question', { id, posee }),
  supprimerLigne: (table: 'symptomes' | 'rappels' | 'questions', id: number) => invoke<void>('supprimer_ligne', { table, id }),
  preparerQuestions: (texte: string) => invoke<string[]>('preparer_questions', { texte }),

  demander: (question: string, morceau: (t: string) => void) => enFlux<Reponse>('demander', { question }, morceau),

  exporter: (chemin: string, phrase: string) => invoke<number>('exporter_sauvegarde', { chemin, phrase }),
  restaurer: (chemin: string, phrase: string) => invoke<void>('restaurer_sauvegarde', { chemin, phrase }),
};
