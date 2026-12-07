import { api, type Personne } from '../api';
import { aujourdhui, champ, dateLisible, dire, erreur, h } from '../ui';

/** Journal de symptômes : saisi par l'utilisateur, jamais interprété par le modèle. Il sert
 *  à la fiche de consultation. */
export async function ongletJournal(p: Personne): Promise<HTMLElement> {
  const zone = h('div', {});
  async function dessiner() {
    const lignes = await api.symptomes(p.id);
    const date = h('input', { type: 'date', value: aujourdhui(), required: true });
    const texte = h('textarea', { rows: 3, maxlength: 5000, required: true });
    const form = h('form', { class: 'formulaire carte' },
      h('h3', {}, 'Noter quelque chose'),
      champ('Date', date),
      champ('Ce que vous observez', texte, 'Par exemple : « fièvre à 38,5 le soir, toux sèche ». Sauge ne l’interprète pas.'),
      h('button', { type: 'submit' }, 'Ajouter au journal'),
    );
    form.addEventListener('submit', async (ev) => {
      ev.preventDefault();
      try {
        await api.ajouterSymptome(p.id, { date: date.value, description: texte.value });
        dire('Ajouté au journal.');
        await dessiner();
      } catch (e) {
        erreur(e);
      }
    });
    zone.replaceChildren(form,
      h('h3', {}, 'Journal'),
      lignes.length === 0 ? h('p', {}, 'Le journal est vide.') : h('ul', { class: 'liste' },
        ...lignes.map((l) => {
          const suppr = h('button', { type: 'button', class: 'lien', 'aria-label': `Supprimer la note du ${dateLisible(l.date)}` }, 'Supprimer');
          suppr.addEventListener('click', async () => {
            await api.supprimerLigne('symptomes', l.id as number);
            await dessiner();
          });
          return h('li', {}, h('strong', {}, dateLisible(l.date)), ` : ${l.description} `, suppr);
        }),
      ),
    );
  }
  await dessiner();
  return zone;
}
