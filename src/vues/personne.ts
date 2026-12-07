import { ask } from '@tauri-apps/plugin-dialog';
import { api, type Personne } from '../api';
import { champ, dire, erreur, focaliser, h, titreSection } from '../ui';
import { ongletAnalyses } from './analyses';
import { ongletConsultation } from './consultation';
import { ongletDocuments } from './documents';
import { ongletJournal } from './journal';
import { ongletRappels } from './rappels';

/** Création ou modification d'une personne. Le consentement est exigé (conditions HAI-DEF). */
export function formulairePersonne(p: Personne | null, apres: (id: number) => void, annuler: () => void): HTMLElement {
  const nom = h('input', { type: 'text', required: true, maxlength: 100, value: p?.nom ?? '', autocomplete: 'off' });
  const naissance = h('input', { type: 'date', value: p?.naissance ?? '' });
  const zone = (v: string) => h('textarea', { rows: 3, maxlength: 5000, value: v });
  const allergies = zone(p?.allergies ?? '');
  const traitements = zone(p?.traitements ?? '');
  const antecedents = zone(p?.antecedents ?? '');
  const vaccins = zone(p?.vaccins ?? '');

  const radio = (valeur: string, libelle: string) => {
    const r = h('input', { type: 'radio', name: 'consentement', value: valeur, id: `consentement-${valeur}`, checked: p?.consentement === valeur });
    return h('div', { class: 'case' }, r, h('label', { for: `consentement-${valeur}` }, libelle));
  };

  const form = h('form', { class: 'formulaire' },
    champ('Nom ou prénom', nom),
    champ('Date de naissance (facultatif)', naissance),
    champ('Allergies', allergies, 'Telles que vous les connaissez.'),
    champ('Traitements en cours', traitements, 'Recopiés de vos ordonnances. Sauge ne les vérifie pas.'),
    champ('Antécédents', antecedents),
    champ('Vaccins', vaccins),
    h('fieldset', {},
      h('legend', {}, 'Consentement'),
      h('p', { class: 'aide' }, 'Un dossier de santé ne se tient qu’avec l’accord de la personne concernée.'),
      radio('personne', 'Ce dossier est le mien, ou la personne a donné son accord.'),
      radio('representant', 'Je suis le parent ou le représentant légal de cette personne.'),
    ),
    h('div', { class: 'actions' },
      h('button', { type: 'submit' }, p ? 'Enregistrer' : 'Créer le dossier'),
      h('button', { type: 'button', class: 'secondaire', onclick: annuler }, 'Annuler'),
    ),
  );
  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const choix = form.querySelector<HTMLInputElement>('input[name="consentement"]:checked');
    if (!choix) return dire('Indiquez le consentement avant d’enregistrer.');
    try {
      const id = await api.enregistrerPersonne({
        id: p?.id ?? 0,
        nom: nom.value,
        naissance: naissance.value || null,
        allergies: allergies.value,
        traitements: traitements.value,
        antecedents: antecedents.value,
        vaccins: vaccins.value,
        consentement: choix.value as Personne['consentement'],
      });
      dire('Dossier enregistré.');
      apres(id);
    } catch (e) {
      erreur(e);
    }
  });
  return h('section', {}, titreSection(p ? `Modifier le dossier de ${p.nom}` : 'Ajouter une personne'), form);
}

const ONGLETS = [
  ['dossier', 'Dossier'],
  ['documents', 'Documents'],
  ['analyses', 'Analyses'],
  ['journal', 'Journal'],
  ['rappels', 'Rappels'],
  ['consultation', 'Consultation'],
] as const;
type Onglet = (typeof ONGLETS)[number][0];

function vueDossier(p: Personne, recharger: () => void): HTMLElement {
  const ligne = (t: string, v: string) => [h('dt', {}, t), h('dd', {}, v.trim() || 'Non renseigné')];
  const modifier = h('button', { type: 'button', class: 'secondaire' }, 'Modifier');
  const supprimer = h('button', { type: 'button', class: 'danger' }, 'Supprimer ce dossier');
  const zone = h('div', {},
    h('dl', { class: 'fiche' },
      ...ligne('Date de naissance', p.naissance ?? ''),
      ...ligne('Allergies', p.allergies),
      ...ligne('Traitements en cours', p.traitements),
      ...ligne('Antécédents', p.antecedents),
      ...ligne('Vaccins', p.vaccins),
      ...ligne('Consentement', p.consentement === 'representant' ? 'Tenu par son représentant légal' : 'Accord de la personne'),
    ),
    h('div', { class: 'actions' }, modifier, supprimer),
  );
  modifier.addEventListener('click', () => {
    zone.replaceChildren(formulairePersonne(p, () => recharger(), () => recharger()));
    focaliser(zone);
  });
  supprimer.addEventListener('click', async () => {
    const ok = await ask(
      `Supprimer définitivement le dossier de ${p.nom}, avec ses documents, analyses, journal, rappels et questions ? Cette action ne s’annule pas.`,
      { title: 'Supprimer le dossier', kind: 'warning', okLabel: 'Supprimer', cancelLabel: 'Annuler' },
    );
    if (!ok) return;
    try {
      await api.supprimerPersonne(p.id);
      dire(`Dossier de ${p.nom} supprimé.`);
      recharger();
    } catch (e) {
      erreur(e);
    }
  });
  return zone;
}

/** Le dossier d'une personne, en onglets (motif ARIA « tabs », flèches gauche et droite). */
export async function vuePersonne(p: Personne, naviguer: (c?: { type: 'personne'; id: number }) => Promise<void>, initial: Onglet = 'dossier'): Promise<HTMLElement> {
  const panneau = h('div', { role: 'tabpanel', id: 'panneau-personne', tabindex: 0 });
  const boutons = ONGLETS.map(([cle, libelle]) =>
    h('button', { type: 'button', role: 'tab', id: `onglet-${cle}`, 'aria-controls': 'panneau-personne', 'aria-selected': 'false', tabindex: -1 }, libelle),
  );
  const liste = h('div', { role: 'tablist', 'aria-label': `Dossier de ${p.nom}`, class: 'onglets' }, ...boutons);

  async function ouvrir(cle: Onglet, focus = false) {
    boutons.forEach((b, i) => {
      const actif = ONGLETS[i][0] === cle;
      b.setAttribute('aria-selected', String(actif));
      b.tabIndex = actif ? 0 : -1;
      if (actif && focus) b.focus();
    });
    panneau.setAttribute('aria-labelledby', `onglet-${cle}`);
    const recharger = () => void naviguer({ type: 'personne', id: p.id });
    try {
      switch (cle) {
        case 'dossier': return panneau.replaceChildren(vueDossier(p, recharger));
        case 'documents': return panneau.replaceChildren(await ongletDocuments(p));
        case 'analyses': return panneau.replaceChildren(await ongletAnalyses(p));
        case 'journal': return panneau.replaceChildren(await ongletJournal(p));
        case 'rappels': return panneau.replaceChildren(await ongletRappels(p));
        case 'consultation': return panneau.replaceChildren(await ongletConsultation(p));
      }
    } catch (e) {
      erreur(e);
    }
  }
  boutons.forEach((b, i) => {
    b.addEventListener('click', () => void ouvrir(ONGLETS[i][0]));
    b.addEventListener('keydown', (ev) => {
      const k = (ev as KeyboardEvent).key;
      const n = ONGLETS.length;
      const j = k === 'ArrowRight' ? (i + 1) % n : k === 'ArrowLeft' ? (i - 1 + n) % n : k === 'Home' ? 0 : k === 'End' ? n - 1 : -1;
      if (j >= 0) {
        ev.preventDefault();
        void ouvrir(ONGLETS[j][0], true);
      }
    });
  });
  await ouvrir(initial);
  return h('section', {}, titreSection(p.nom), liste, panneau);
}
