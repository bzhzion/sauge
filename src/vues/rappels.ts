import { api, type Personne } from '../api';
import { aujourdhui, champ, dateLisible, dire, erreur, h } from '../ui';

export const GENRES_RAPPEL: Record<string, string> = {
  rendez_vous: 'Rendez-vous',
  ordonnance: 'Renouvellement d’ordonnance',
  vaccin: 'Vaccin',
};

/** Rappels de dates saisies par l'utilisateur. Aucun rappel de prise ni de dose. */
export async function ongletRappels(p: Personne): Promise<HTMLElement> {
  const zone = h('div', {});
  async function dessiner() {
    const rappels = await api.rappels(p.id);
    const titre = h('input', { type: 'text', maxlength: 200, required: true });
    const date = h('input', { type: 'date', value: aujourdhui(), required: true });
    const genre = h('select', {}, ...Object.entries(GENRES_RAPPEL).map(([k, v]) => h('option', { value: k }, v)));
    const form = h('form', { class: 'formulaire carte' },
      h('h3', {}, 'Ajouter un rappel'),
      champ('Type', genre),
      champ('Objet', titre, 'Par exemple : « Dr Martin, pédiatre » ou « ordonnance de lunettes ».'),
      champ('Date', date),
      h('button', { type: 'submit' }, 'Ajouter'),
    );
    form.addEventListener('submit', async (ev) => {
      ev.preventDefault();
      try {
        await api.ajouterRappel(p.id, { titre: titre.value, date: date.value, genre: genre.value });
        dire('Rappel ajouté. Il apparaît aussi sur l’accueil.');
        await dessiner();
      } catch (e) {
        erreur(e);
      }
    });
    zone.replaceChildren(form, h('h3', {}, 'Rappels'),
      rappels.length === 0 ? h('p', {}, 'Aucun rappel.') : h('ul', { class: 'liste' },
        ...rappels.map((r) => {
          const id = `rappel-${r.id}`;
          const fait = h('input', { type: 'checkbox', id, checked: !!r.fait });
          fait.addEventListener('change', async () => {
            await api.marquerRappel(r.id as number, fait.checked);
            await dessiner();
          });
          const suppr = h('button', { type: 'button', class: 'lien', 'aria-label': `Supprimer le rappel ${r.titre}` }, 'Supprimer');
          suppr.addEventListener('click', async () => {
            await api.supprimerLigne('rappels', r.id as number);
            await dessiner();
          });
          return h('li', { class: r.fait ? 'fait' : '' },
            fait, h('label', { for: id }, `${dateLisible(r.date)} : ${GENRES_RAPPEL[r.genre] ?? r.genre}, ${r.titre}`), ' ', suppr);
        }),
      ),
    );
  }
  await dessiner();
  return zone;
}
