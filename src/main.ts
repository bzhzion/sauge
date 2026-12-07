import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';

interface EtatFichier {
  identifiant: string;
  nom: string;
  taille: number;
  recu: number;
  complet: boolean;
}

interface Resume {
  version: string;
  conditions_acceptees: boolean;
  modeles: EtatFichier[];
  moteur_pret: boolean;
}

type Reponse = { type: 'Urgence'; texte: string } | { type: 'Texte'; texte: string };

interface Progression {
  identifiant: string;
  recu: number;
  taille: number;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const message = $<HTMLParagraphElement>('message');
const etapes = {
  conditions: $<HTMLElement>('etape-conditions'),
  telechargement: $<HTMLElement>('etape-telechargement'),
  questions: $<HTMLElement>('etape-questions'),
};

function montrer(etape: keyof typeof etapes) {
  for (const [nom, section] of Object.entries(etapes)) section.hidden = nom !== etape;
  // Le focus suit l'étape, pour le clavier et les lecteurs d'écran.
  etapes[etape].querySelector<HTMLElement>('h2')?.setAttribute('tabindex', '-1');
  etapes[etape].querySelector<HTMLElement>('h2')?.focus();
}

function dire(texte: string) {
  message.textContent = texte;
}

const go = (octets: number) => `${(octets / 1e9).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} Go`;

function afficherFichiers(modeles: EtatFichier[]) {
  const liste = $<HTMLUListElement>('fichiers');
  liste.replaceChildren(
    ...modeles.map((m) => {
      const li = document.createElement('li');
      const nom = document.createElement('span');
      nom.textContent = m.nom;
      const barre = document.createElement('progress');
      barre.id = `barre-${m.identifiant}`;
      barre.max = m.taille;
      barre.value = m.recu;
      barre.setAttribute('aria-label', m.nom);
      const detail = document.createElement('span');
      detail.id = `detail-${m.identifiant}`;
      detail.textContent = m.complet ? 'Prêt' : `${go(m.recu)} sur ${go(m.taille)}`;
      li.append(nom, barre, detail);
      return li;
    }),
  );
}

async function actualiser() {
  const r = await invoke<Resume>('resume');
  $<HTMLSpanElement>('version').textContent = `Sauge ${r.version}`;
  if (!r.conditions_acceptees) return montrer('conditions');
  if (!r.modeles.every((m) => m.complet)) {
    afficherFichiers(r.modeles);
    return montrer('telechargement');
  }
  montrer('questions');
  if (!r.moteur_pret) {
    dire('Démarrage du moteur. La première fois, cela peut prendre une minute.');
    try {
      await invoke('demarrer_moteur');
      dire('Prêt.');
    } catch (e) {
      dire(`Le moteur n'a pas démarré : ${e}`);
    }
  }
}

// Liens externes : ouverts dans le navigateur du système, jamais dans la fenêtre de Sauge.
document.addEventListener('click', (ev) => {
  const lien = (ev.target as HTMLElement).closest('a[href^="https://"]');
  if (!lien) return;
  ev.preventDefault();
  void openUrl((lien as HTMLAnchorElement).href);
});

const caseConditions = $<HTMLInputElement>('case-conditions');
const accepter = $<HTMLButtonElement>('accepter');
caseConditions.addEventListener('change', () => (accepter.disabled = !caseConditions.checked));
accepter.addEventListener('click', async () => {
  try {
    await invoke('accepter_conditions');
    await actualiser();
  } catch (e) {
    dire(String(e));
  }
});

const boutonTelecharger = $<HTMLButtonElement>('telecharger');
const boutonInterrompre = $<HTMLButtonElement>('interrompre');
boutonTelecharger.addEventListener('click', async () => {
  boutonTelecharger.disabled = true;
  boutonInterrompre.hidden = false;
  dire('Téléchargement en cours. Vous pouvez interrompre et reprendre plus tard.');
  try {
    await invoke('telecharger');
    dire('Modèle téléchargé et vérifié.');
    await actualiser();
  } catch (e) {
    dire(String(e));
  } finally {
    boutonTelecharger.disabled = false;
    boutonInterrompre.hidden = true;
  }
});
boutonInterrompre.addEventListener('click', () => void invoke('interrompre'));

void listen<Progression>('progression', ({ payload: p }) => {
  const barre = document.getElementById(`barre-${p.identifiant}`) as HTMLProgressElement | null;
  const detail = document.getElementById(`detail-${p.identifiant}`);
  if (barre) barre.value = p.recu;
  if (detail) detail.textContent = p.recu >= p.taille ? 'Vérification…' : `${go(p.recu)} sur ${go(p.taille)}`;
});

function ajouterAuFil(auteur: 'vous' | 'sauge' | 'urgence', texte: string) {
  const bloc = document.createElement('div');
  bloc.className = `bulle bulle-${auteur}`;
  const qui = document.createElement('strong');
  qui.textContent = auteur === 'vous' ? 'Vous' : auteur === 'urgence' ? 'Urgence' : 'Sauge';
  const corps = document.createElement('p');
  // textContent et jamais innerHTML : la réponse du modèle n'est pas du HTML de confiance.
  corps.textContent = texte;
  bloc.append(qui, corps);
  $<HTMLDivElement>('fil').append(bloc);
}

$<HTMLFormElement>('formulaire').addEventListener('submit', async (ev) => {
  ev.preventDefault();
  const champ = $<HTMLTextAreaElement>('question');
  const envoyer = $<HTMLButtonElement>('envoyer');
  const question = champ.value.trim();
  if (!question) return;
  ajouterAuFil('vous', question);
  champ.value = '';
  envoyer.disabled = true;
  dire('Sauge réfléchit…');
  try {
    const r = await invoke<Reponse>('demander', { question });
    ajouterAuFil(r.type === 'Urgence' ? 'urgence' : 'sauge', r.texte);
    dire('');
  } catch (e) {
    dire(String(e));
  } finally {
    envoyer.disabled = false;
    champ.focus();
  }
});

void actualiser();
