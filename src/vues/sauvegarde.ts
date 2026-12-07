import { open, save } from '@tauri-apps/plugin-dialog';
import { api } from '../api';
import { champ, dire, erreur, h, titreSection } from '../ui';

const MIN = 12;

function exporter(): HTMLElement {
  const p1 = h('input', { type: 'password', autocomplete: 'new-password', minlength: MIN, required: true });
  const p2 = h('input', { type: 'password', autocomplete: 'new-password', minlength: MIN, required: true });
  const bouton = h('button', { type: 'submit' }, 'Choisir l’emplacement et sauvegarder');
  const form = h('form', { class: 'formulaire carte' },
    h('h3', {}, 'Faire une sauvegarde'),
    h('p', {}, 'Un seul fichier chiffré, avec tout le foyer : dossiers, documents, analyses, journal, rappels et questions. Copiez-le sur une clé USB ou un disque externe.'),
    h('p', { class: 'alerte-douce' }, `Notez la phrase secrète en lieu sûr. Sans elle, personne ne peut ouvrir la sauvegarde, pas même l’association. Au moins ${MIN} caractères.`),
    champ('Phrase secrète', p1),
    champ('La même phrase, encore une fois', p2),
    bouton,
  );
  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    if (p1.value.length < MIN) return dire(`La phrase doit faire au moins ${MIN} caractères.`);
    if (p1.value !== p2.value) return dire('Les deux phrases ne sont pas identiques.');
    const date = new Date().toISOString().slice(0, 10);
    const chemin = await save({ defaultPath: `foyer-${date}.sauge`, filters: [{ name: 'Sauvegarde Sauge', extensions: ['sauge'] }] });
    if (!chemin) return;
    bouton.disabled = true;
    dire('Sauvegarde en cours, puis vérification par relecture…');
    try {
      const n = await api.exporter(chemin, p1.value);
      p1.value = p2.value = '';
      dire(`Sauvegarde faite et vérifiée : ${n} document(s) inclus.`);
    } catch (e) {
      erreur(e);
    } finally {
      bouton.disabled = false;
    }
  });
  return form;
}

function restaurer(apres: () => void): HTMLElement {
  let chemin: string | null = null;
  const choisi = h('p', { class: 'aide', 'aria-live': 'polite' }, 'Aucun fichier choisi.');
  const choisir = h('button', { type: 'button', class: 'secondaire' }, 'Choisir la sauvegarde…');
  const phrase = h('input', { type: 'password', autocomplete: 'off', required: true });
  const accord = h('input', { type: 'checkbox', id: 'accord-restauration' });
  const bouton = h('button', { type: 'submit', class: 'danger', disabled: true }, 'Restaurer');
  const majBouton = () => (bouton.disabled = !(accord.checked && chemin));
  accord.addEventListener('change', majBouton);
  choisir.addEventListener('click', async () => {
    const r = await open({ multiple: false, directory: false, filters: [{ name: 'Sauvegarde Sauge', extensions: ['sauge'] }] });
    if (typeof r === 'string') {
      chemin = r;
      choisi.textContent = `Fichier : ${r.split(/[\\/]/).pop()}`;
      majBouton();
    }
  });
  const form = h('form', { class: 'formulaire carte' },
    h('h3', {}, 'Restaurer une sauvegarde'),
    h('p', { class: 'alerte-douce' }, 'La restauration remplace tout le foyer actuel par celui de la sauvegarde. L’état actuel est gardé à côté, sous le nom « avant-restauration ».'),
    h('div', { class: 'champ' }, choisir, choisi),
    champ('Phrase secrète de cette sauvegarde', phrase),
    h('div', { class: 'case' }, accord, h('label', { for: 'accord-restauration' }, 'Je comprends que le foyer actuel sera remplacé.')),
    bouton,
  );
  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    if (!chemin || !accord.checked) return;
    bouton.disabled = true;
    dire('Restauration en cours…');
    try {
      await api.restaurer(chemin, phrase.value);
      phrase.value = '';
      dire('Sauvegarde restaurée.');
      apres();
    } catch (e) {
      erreur(e);
      majBouton();
    }
  });
  return form;
}

export function vueSauvegarde(apres: () => void): HTMLElement {
  return h('section', {}, titreSection('Sauvegarde'), exporter(), restaurer(apres));
}
