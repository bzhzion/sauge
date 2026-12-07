import { ask, open } from '@tauri-apps/plugin-dialog';
import { api, type Document, type Personne, type Proposee } from '../api';
import { champ, dateLisible, dire, erreur, focaliser, h, lireNombre, nombreFr } from '../ui';

export const GENRES_DOCUMENT: Record<string, string> = {
  analyse: 'Analyse de biologie',
  ordonnance: 'Ordonnance',
  compte_rendu: 'Compte rendu',
  imagerie: 'Imagerie (radio, échographie…)',
  autre: 'Autre',
};

function selectGenre(valeur = 'analyse') {
  const s = h('select', {});
  for (const [cle, lib] of Object.entries(GENRES_DOCUMENT)) s.append(h('option', { value: cle, selected: cle === valeur }, lib));
  return s;
}

function formulaireImport(p: Personne, apres: () => void): HTMLElement {
  let chemin: string | null = null;
  const choisi = h('p', { class: 'aide', 'aria-live': 'polite' }, 'Aucun fichier choisi.');
  const choisir = h('button', { type: 'button', class: 'secondaire' }, 'Choisir un fichier…');
  const titre = h('input', { type: 'text', maxlength: 200, required: true });
  const genre = selectGenre();
  const date = h('input', { type: 'date' });
  choisir.addEventListener('click', async () => {
    const r = await open({ multiple: false, directory: false, filters: [{ name: 'PDF ou photo', extensions: ['pdf', 'png', 'jpg', 'jpeg', 'webp'] }] });
    if (typeof r === 'string') {
      chemin = r;
      const nom = r.split(/[\\/]/).pop() ?? r;
      choisi.textContent = `Fichier : ${nom}`;
      if (!titre.value) titre.value = nom.replace(/\.[^.]+$/, '');
    }
  });
  const form = h('form', { class: 'formulaire carte' },
    h('h3', {}, 'Ajouter un document'),
    h('div', { class: 'champ' }, choisir, choisi),
    champ('Titre', titre),
    champ('Type', genre),
    champ('Date du document', date),
    h('p', { class: 'aide' }, 'Sauge garde une copie dans son dossier. Le fichier d’origine reste où il est.'),
    h('button', { type: 'submit' }, 'Ajouter'),
  );
  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    if (!chemin) return dire('Choisissez d’abord un fichier.');
    try {
      await api.importerDocument({ personneId: p.id, chemin, titre: titre.value, genre: genre.value, dateDoc: date.value || null });
      dire('Document ajouté.');
      apres();
    } catch (e) {
      erreur(e);
    }
  });
  return form;
}

/** Relecture des valeurs lues : rien n'est enregistré sans validation, document à côté. */
function relecture(p: Personne, d: Document, date: string | null, props: Proposee[], image: string | null, texte: string | null, apres: () => void): HTMLElement {
  const champDate = h('input', { type: 'date', value: date ?? d.date_doc ?? '', required: true });
  const lignes = props.map((x) => {
    const garder = h('input', { type: 'checkbox', checked: x.valeur !== null, 'aria-label': `Garder ${x.libelle}` });
    const libelle = h('input', { type: 'text', value: x.libelle, 'aria-label': `Nom de l’analyse lue : ${x.lu}`, class: 'large' });
    const valeur = h('input', { type: 'text', inputmode: 'decimal', value: nombreFr(x.valeur), 'aria-label': `Valeur de ${x.libelle}` });
    const unite = h('input', { type: 'text', value: x.unite, 'aria-label': `Unité de ${x.libelle}`, size: 8 });
    const rb = h('input', { type: 'text', inputmode: 'decimal', value: nombreFr(x.ref_basse), 'aria-label': `Référence basse de ${x.libelle}`, size: 6 });
    const rh = h('input', { type: 'text', inputmode: 'decimal', value: nombreFr(x.ref_haute), 'aria-label': `Référence haute de ${x.libelle}`, size: 6 });
    const tr = h('tr', {},
      h('td', {}, garder), h('td', {}, libelle), h('td', {}, valeur), h('td', {}, unite), h('td', {}, rb), h('td', {}, rh),
      h('td', { class: 'lu' }, x.lu, x.reconnu ? null : h('span', { class: 'etiquette' }, ' analyse non reconnue, courbe à part')),
    );
    return { x, tr, garder, libelle, valeur, unite, rb, rh };
  });
  const enregistrer = h('button', { type: 'button' }, 'Enregistrer les valeurs cochées');
  enregistrer.addEventListener('click', async () => {
    if (!champDate.value) return dire('Indiquez la date du prélèvement.');
    const choisies = lignes.filter((l) => l.garder.checked);
    const manquantes = choisies.filter((l) => lireNombre(l.valeur.value) === null);
    if (manquantes.length) return dire(`Valeur illisible pour : ${manquantes.map((l) => l.libelle.value).join(', ')}.`);
    try {
      const n = await api.enregistrerValeurs(p.id, choisies.map((l) => ({
        code: l.x.code,
        libelle: l.libelle.value,
        valeur: lireNombre(l.valeur.value) as number,
        unite: l.unite.value,
        ref_basse: lireNombre(l.rb.value),
        ref_haute: lireNombre(l.rh.value),
        date: champDate.value,
        document_id: d.id,
      })));
      dire(`${n} valeur(s) enregistrée(s). Elles apparaissent dans l’onglet Analyses.`);
      apres();
    } catch (e) {
      erreur(e);
    }
  });
  const source = image
    ? h('img', { src: image, alt: `Document : ${d.titre}`, class: 'source' })
    : h('pre', { class: 'source texte-source' }, texte ?? '');
  return h('div', { class: 'relecture' },
    h('h3', { tabindex: -1 }, 'Vérifier les valeurs lues'),
    h('p', { class: 'alerte-douce' }, 'Le modèle peut mal lire. Comparez chaque ligne avec le document avant d’enregistrer. Les valeurs de référence sont celles du laboratoire.'),
    h('div', { class: 'cote-a-cote' },
      h('div', { class: 'panneau-source' }, source),
      h('div', {},
        champ('Date du prélèvement', champDate),
        h('div', { class: 'defilable' }, h('table', { class: 'tableau' },
          h('caption', {}, 'Valeurs proposées'),
          h('thead', {}, h('tr', {}, ...['Garder', 'Analyse', 'Valeur', 'Unité', 'Réf. basse', 'Réf. haute', 'Lu sur le document'].map((t) => h('th', { scope: 'col' }, t)))),
          h('tbody', {}, ...lignes.map((l) => l.tr)),
        )),
        enregistrer,
      ),
    ),
  );
}

function ligneDocument(p: Personne, d: Document, zoneTravail: HTMLElement, recharger: () => void): HTMLElement {
  const actions = h('div', { class: 'actions' });
  const bouton = (libelle: string, action: () => Promise<void>, classe = 'secondaire') => {
    const b = h('button', { type: 'button', class: classe }, libelle);
    b.addEventListener('click', async () => {
      b.disabled = true;
      try {
        await action();
      } catch (e) {
        erreur(e);
      } finally {
        b.disabled = false;
      }
    });
    actions.append(b);
  };
  bouton('Voir', async () => {
    const a = await api.apercu(d.id);
    zoneTravail.replaceChildren(h('h3', { tabindex: -1 }, d.titre),
      a.image ? h('img', { src: a.image, alt: `Document : ${d.titre}`, class: 'source' }) : h('pre', { class: 'texte-source' }, a.texte ?? 'Ce PDF ne contient pas de texte. Utilisez « Ouvrir ».'));
    focaliser(zoneTravail);
  });
  bouton('Ouvrir', () => api.ouvrirDocument(d.id));
  if (d.genre === 'analyse') {
    bouton('Lire les valeurs', async () => {
      dire('Lecture du document par le modèle, environ 30 secondes…');
      const [l, a] = await Promise.all([api.lireAnalyse(d.id), api.apercu(d.id)]);
      dire(`${l.propositions.length} ligne(s) lue(s). Vérifiez-les.`);
      zoneTravail.replaceChildren(relecture(p, d, l.date, l.propositions, a.image, a.texte, recharger));
      zoneTravail.querySelector<HTMLElement>('h3')?.focus();
    });
  }
  if (d.genre !== 'analyse') {
    bouton(d.resume ? 'Refaire le résumé' : 'Résumer simplement', async () => {
      const sortie = h('div', { class: 'reponse', 'aria-live': 'off' });
      zoneTravail.replaceChildren(h('h3', { tabindex: -1 }, `Résumé : ${d.titre}`),
        h('p', { class: 'alerte-douce' }, 'Résumé produit par le modèle à partir du document. Il peut contenir des erreurs : le document fait foi.'), sortie);
      focaliser(zoneTravail);
      dire('Résumé en cours…');
      const r = await api.resumer(d.id, (t) => sortie.append(t));
      sortie.textContent = r;
      dire('Résumé terminé et enregistré.');
    });
  }
  bouton('Supprimer', async () => {
    if (!(await ask(`Supprimer le document « ${d.titre} » ? Les valeurs déjà enregistrées restent.`, { kind: 'warning', okLabel: 'Supprimer', cancelLabel: 'Annuler' }))) return;
    await api.supprimerDocument(d.id);
    dire('Document supprimé.');
    recharger();
  }, 'danger');

  return h('li', { class: 'document' },
    h('div', {}, h('strong', {}, d.titre), h('span', { class: 'meta' }, ` ${GENRES_DOCUMENT[d.genre] ?? d.genre}, ${dateLisible(d.date_doc)}`)),
    d.resume ? h('details', {}, h('summary', {}, 'Résumé enregistré'), h('p', { class: 'reponse' }, d.resume)) : null,
    actions,
  );
}

export async function ongletDocuments(p: Personne): Promise<HTMLElement> {
  const zone = h('div', {});
  const zoneTravail = h('div', { class: 'travail' });
  async function dessiner() {
    const docs = await api.documents(p.id);
    zone.replaceChildren(
      formulaireImport(p, () => void dessiner()),
      h('h3', {}, `Documents (${docs.length})`),
      docs.length ? h('ul', { class: 'liste-documents' }, ...docs.map((d) => ligneDocument(p, d, zoneTravail, () => void dessiner()))) : h('p', {}, 'Aucun document pour l’instant.'),
      zoneTravail,
    );
  }
  await dessiner();
  return zone;
}
