import { api, type Personne } from '../api';
import { aujourdhui, dateLisible, h, titreSection } from '../ui';

const GENRES: Record<string, string> = { rendez_vous: 'Rendez-vous', ordonnance: 'Renouvellement d’ordonnance', vaccin: 'Vaccin' };

/** Accueil : les rappels à venir de tout le foyer, et l'accès à chaque personne. */
export async function vueAccueil(personnes: Personne[], ouvrir: (id: number) => void): Promise<HTMLElement> {
  const noms = new Map(personnes.map((p) => [p.id, p.nom]));
  const rappels = (await api.rappels(null)).filter((r) => !r.fait);
  const ajd = aujourdhui();
  const dans30 = new Date(Date.now() + 30 * 864e5).toISOString().slice(0, 10);
  const proches = rappels.filter((r) => r.date <= dans30);

  const section = h('section', {}, titreSection('Accueil'));
  if (personnes.length === 0) {
    section.append(
      h('p', {}, 'Commencez par ajouter une personne du foyer, dans le menu « Ajouter une personne ».'),
      h('p', {}, 'Chaque personne a son dossier : documents, analyses, journal, rappels et fiche pour le médecin.'),
    );
    return section;
  }
  section.append(h('h3', {}, 'Dans les 30 prochains jours'));
  if (proches.length === 0) {
    section.append(h('p', {}, 'Aucun rappel.'));
  } else {
    section.append(h('ul', { class: 'liste' },
      ...proches.map((r) => h('li', { class: r.date < ajd ? 'en-retard' : '' },
        h('strong', {}, dateLisible(r.date)),
        ` : ${GENRES[r.genre] ?? r.genre}, ${r.titre} (${noms.get(r.personne_id ?? 0) ?? '?'})`,
        r.date < ajd ? h('span', { class: 'etiquette' }, ' date passée') : null,
      )),
    ));
  }
  section.append(h('h3', {}, 'Le foyer'));
  section.append(h('ul', { class: 'liste' },
    ...personnes.map((p) => h('li', {}, h('button', { type: 'button', class: 'lien', onclick: () => ouvrir(p.id) }, p.nom))),
  ));
  return section;
}
