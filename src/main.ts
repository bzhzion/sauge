// Mise en route (conditions, modèle, moteur), puis navigation dans le foyer.
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';
import { api, type EtatFichier, type Personne, type Resume } from './api';
import { dire, erreur, focaliser, h, titreSection } from './ui';
import { vueAccueil } from './vues/accueil';
import { vuePersonne, formulairePersonne } from './vues/personne';
import { vueQuestions } from './vues/questions';
import { vueSauvegarde } from './vues/sauvegarde';
import { vueCorpus } from './vues/corpus';

const contenu = document.getElementById('contenu') as HTMLElement;
const navigation = document.getElementById('navigation') as HTMLElement;
const etatMoteur = document.getElementById('etat-moteur') as HTMLParagraphElement;

// Liens externes : ouverts dans le navigateur du système, jamais dans la fenêtre de Sauge.
document.addEventListener('click', (ev) => {
  const lien = (ev.target as HTMLElement).closest('a[href^="https://"]');
  if (!lien) return;
  ev.preventDefault();
  void openUrl((lien as HTMLAnchorElement).href);
});

function afficher(vue: HTMLElement) {
  contenu.replaceChildren(vue);
  focaliser(contenu);
}

// ── Navigation ───────────────────────────────────────────────────────────────────────────

type Cible = { type: 'accueil' } | { type: 'questions' } | { type: 'sauvegarde' } | { type: 'corpus' } |{ type: 'personne'; id: number } | { type: 'nouvelle' };
let courante: Cible = { type: 'accueil' };

export async function naviguer(cible: Cible = courante): Promise<void> {
  courante = cible;
  try {
    const personnes = await api.personnes();
    dessinerNavigation(personnes);
    switch (cible.type) {
      case 'accueil':
        return afficher(await vueAccueil(personnes, (id) => naviguer({ type: 'personne', id })));
      case 'questions':
        return afficher(vueQuestions(personnes));
      case 'sauvegarde':
        return afficher(vueSauvegarde(() => naviguer({ type: 'accueil' })));
      case 'corpus':
        return afficher(await vueCorpus());
      case 'nouvelle':
        return afficher(
          formulairePersonne(null, async (id) => naviguer({ type: 'personne', id }), () => naviguer({ type: 'accueil' })),
        );
      case 'personne': {
        const p = personnes.find((x) => x.id === cible.id);
        if (!p) return naviguer({ type: 'accueil' });
        return afficher(await vuePersonne(p, naviguer));
      }
    }
  } catch (e) {
    erreur(e);
  }
}

function bouton(libelle: string, cible: Cible, actif: boolean) {
  return h('li', {}, h('button', {
    type: 'button',
    class: 'lien-nav',
    'aria-current': actif ? 'page' : undefined,
    onclick: () => void naviguer(cible),
  }, libelle));
}

function dessinerNavigation(personnes: Personne[]) {
  const est = (t: Cible['type'], id?: number) =>
    courante.type === t && (id === undefined || (courante.type === 'personne' && courante.id === id));
  navigation.replaceChildren(
    h('ul', {},
      bouton('Accueil', { type: 'accueil' }, est('accueil')),
      bouton('Poser une question', { type: 'questions' }, est('questions')),
    ),
    h('h2', { class: 'titre-nav', id: 'titre-foyer' }, 'Le foyer'),
    h('ul', { 'aria-labelledby': 'titre-foyer' },
      ...personnes.map((p) => bouton(p.nom, { type: 'personne', id: p.id }, est('personne', p.id))),
      bouton('+ Ajouter une personne', { type: 'nouvelle' }, est('nouvelle')),
    ),
    h('ul', {},
      bouton('Fiches vérifiées', { type: 'corpus' }, est('corpus')),
      bouton('Sauvegarde', { type: 'sauvegarde' }, est('sauvegarde')),
    ),
  );
  navigation.hidden = false;
}

// ── Mise en route ────────────────────────────────────────────────────────────────────────

function vueConditions(): HTMLElement {
  const caseOk = h('input', { type: 'checkbox', id: 'case-conditions' });
  const continuer = h('button', { type: 'button', disabled: true }, 'Continuer');
  caseOk.addEventListener('change', () => (continuer.disabled = !caseOk.checked));
  continuer.addEventListener('click', async () => {
    try {
      await api.accepterConditions();
      await demarrer();
    } catch (e) {
      erreur(e);
    }
  });
  return h('section', { class: 'etape' },
    titreSection('Conditions du modèle MedGemma'),
    h('p', {}, "Sauge utilise MedGemma 2, un modèle de Google. Pour le télécharger, vous devez accepter ses conditions d'utilisation : les ",
      h('a', { href: 'https://developers.google.com/health-ai-developer-foundations/terms' }, 'conditions Health AI Developer Foundations'),
      ' et leur ',
      h('a', { href: 'https://developers.google.com/health-ai-developer-foundations/prohibited-use-policy' }, "politique d'usages interdits"),
      '.'),
    h('p', {}, 'Elles interdisent notamment :'),
    h('ul', {},
      h('li', {}, "d'utiliser le modèle pour exercer la médecine ou une autre profession réglementée ;"),
      h('li', {}, "de présenter ses réponses comme celles d'un professionnel de santé ;"),
      h('li', {}, "de prendre une décision automatique qui touche la santé ou le bien-être d'une personne ;"),
      h('li', {}, "de suivre une personne sans son consentement."),
    ),
    h('p', {}, "Vous restez seul responsable de l'usage que vous faites des réponses."),
    h('div', { class: 'case' }, caseOk, h('label', { for: 'case-conditions' }, "J'ai lu ces conditions et je les accepte.")),
    continuer,
  );
}

const go = (o: number) => `${(o / 1e9).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} Go`;

function vueTelechargement(modeles: EtatFichier[]): HTMLElement {
  const liste = h('ul', { class: 'fichiers' },
    ...modeles.map((m) => h('li', {},
      h('span', {}, m.nom),
      h('progress', { id: `barre-${m.identifiant}`, max: m.taille, value: m.recu, 'aria-label': m.nom }),
      h('span', { id: `detail-${m.identifiant}` }, m.complet ? 'Prêt' : `${go(m.recu)} sur ${go(m.taille)}`),
    )),
  );
  const lancer = h('button', { type: 'button' }, 'Télécharger');
  const stop = h('button', { type: 'button', class: 'secondaire', hidden: true }, 'Interrompre');
  lancer.addEventListener('click', async () => {
    lancer.disabled = true;
    stop.hidden = false;
    dire('Téléchargement en cours. Vous pouvez interrompre et reprendre plus tard.');
    try {
      await api.telecharger();
      dire('Modèle téléchargé et vérifié.');
      await demarrer();
    } catch (e) {
      erreur(e);
    } finally {
      lancer.disabled = false;
      stop.hidden = true;
    }
  });
  stop.addEventListener('click', () => void api.interrompre());
  return h('section', { class: 'etape' },
    titreSection('Télécharger le modèle'),
    h('p', {}, 'Environ 6 Go, une seule fois, avec la dernière version des fiches vérifiées. Ensuite, Sauge fonctionne sans Internet.'),
    liste,
    h('div', { class: 'actions' }, lancer, stop),
  );
}

void listen<{ identifiant: string; recu: number; taille: number }>('progression', ({ payload: p }) => {
  const barre = document.getElementById(`barre-${p.identifiant}`) as HTMLProgressElement | null;
  const detail = document.getElementById(`detail-${p.identifiant}`);
  if (barre) barre.value = p.recu;
  if (detail) detail.textContent = p.recu >= p.taille ? 'Vérification…' : `${go(p.recu)} sur ${go(p.taille)}`;
});

function decrireCarte(r: Resume) {
  if (!r.moteur_pret || !r.carte) return 'Moteur : démarrage…';
  return r.carte.nom
    ? `Moteur prêt : ${r.carte.nom}${r.carte.couches ? ` (${r.carte.couches} couches sur la carte)` : ''}`
    : 'Moteur prêt : processeur seul (réponses lentes)';
}

async function demarrer() {
  const r = await api.resume();
  (document.getElementById('version') as HTMLElement).textContent = `Sauge ${r.version}`;
  if (!r.conditions_acceptees) return afficher(vueConditions());
  if (!r.modeles.every((m) => m.complet)) return afficher(vueTelechargement(r.modeles));

  // Le foyer est utilisable tout de suite ; le moteur démarre en arrière-plan.
  await naviguer({ type: 'accueil' });
  if (!r.moteur_pret) {
    etatMoteur.textContent = 'Moteur : démarrage, environ 30 secondes…';
    try {
      await api.demarrerMoteur();
    } catch (e) {
      etatMoteur.textContent = `Moteur : ne démarre pas (${String(e)})`;
      return;
    }
  }
  etatMoteur.textContent = decrireCarte(await api.resume());
}

void demarrer();
