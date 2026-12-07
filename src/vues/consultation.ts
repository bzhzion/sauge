import { api, type Personne, type Valeur } from '../api';
import { aujourdhui, champ, dateLisible, dire, erreur, h, nombreFr } from '../ui';

/** Date ISO d'il y a `jours` jours. */
function ilYa(jours: number): string {
  const d = new Date();
  d.setDate(d.getDate() - jours);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Fiche à imprimer ou à montrer au médecin. Elle ne contient que ce que l'utilisateur a saisi
 *  ou validé : aucune phrase du modèle n'y entre sans être relue et cochée. */
export async function ongletConsultation(p: Personne): Promise<HTMLElement> {
  const zone = h('div', {});
  async function dessiner() {
    const [valeurs, symptomes, questions] = await Promise.all([api.valeurs(p.id), api.symptomes(p.id), api.questions(p.id)]);
    const dernieres = new Map<string, Valeur>();
    for (const v of valeurs) {
      const d = dernieres.get(v.code);
      if (!d || v.date > d.date) dernieres.set(v.code, v);
    }
    const depuis = ilYa(90);
    const recents = symptomes.filter((s) => s.date >= depuis);
    const ouvertes = questions.filter((q) => !q.posee);

    const ligne = (t: string, v: string) => [h('dt', {}, t), h('dd', {}, v.trim() || 'Non renseigné')];
    const fiche = h('article', { class: 'fiche-consultation', 'aria-labelledby': 'titre-fiche' },
      h('h3', { id: 'titre-fiche' }, `Fiche de consultation : ${p.nom}`),
      h('p', { class: 'meta' }, `Préparée le ${dateLisible(aujourdhui())} avec Sauge, à partir des informations saisies par le foyer.`),
      h('dl', { class: 'fiche' },
        ...ligne('Date de naissance', p.naissance ? dateLisible(p.naissance) : ''),
        ...ligne('Allergies', p.allergies),
        ...ligne('Traitements en cours', p.traitements),
        ...ligne('Antécédents', p.antecedents),
        ...ligne('Vaccins', p.vaccins),
      ),
      h('h4', {}, 'Dernières analyses'),
      dernieres.size === 0 ? h('p', {}, 'Aucune valeur enregistrée.') : h('table', { class: 'tableau' },
        h('thead', {}, h('tr', {}, ...['Analyse', 'Valeur', 'Référence du laboratoire', 'Date'].map((t) => h('th', { scope: 'col' }, t)))),
        h('tbody', {}, ...[...dernieres.values()].map((v) => h('tr', {},
          h('th', { scope: 'row' }, v.libelle),
          h('td', {}, `${nombreFr(v.valeur)} ${v.unite}`),
          h('td', {}, v.ref_basse !== null || v.ref_haute !== null ? `${nombreFr(v.ref_basse) || '…'} à ${nombreFr(v.ref_haute) || '…'} ${v.unite}` : 'non imprimée'),
          h('td', {}, dateLisible(v.date)),
        ))),
      ),
      h('h4', {}, 'Journal des 90 derniers jours'),
      recents.length === 0 ? h('p', {}, 'Rien de noté.') : h('ul', {}, ...recents.map((s) => h('li', {}, h('strong', {}, dateLisible(s.date)), ` : ${s.description}`))),
      h('h4', {}, 'Questions à poser'),
      ouvertes.length === 0 ? h('p', {}, 'Aucune question en attente.') : h('ul', { class: 'liste' },
        ...ouvertes.map((q) => {
          const id = `question-${q.id}`;
          const posee = h('input', { type: 'checkbox', id, class: 'ecran-seul' });
          posee.addEventListener('change', async () => {
            await api.marquerQuestion(q.id, true);
            dire('Question marquée comme posée.');
            await dessiner();
          });
          const suppr = h('button', { type: 'button', class: 'lien ecran-seul', 'aria-label': `Supprimer la question : ${q.texte}` }, 'Supprimer');
          suppr.addEventListener('click', async () => {
            await api.supprimerLigne('questions', q.id);
            await dessiner();
          });
          return h('li', {}, posee, h('label', { for: id }, q.texte), ' ', suppr);
        }),
      ),
    );

    // Ajout d'une question à la main.
    const nouvelle = h('input', { type: 'text', maxlength: 500 });
    const ajout = h('form', { class: 'formulaire carte ecran-seul' },
      h('h3', {}, 'Ajouter une question'),
      champ('Question', nouvelle),
      h('button', { type: 'submit' }, 'Ajouter'),
    );
    ajout.addEventListener('submit', async (ev) => {
      ev.preventDefault();
      if (!nouvelle.value.trim()) return;
      try {
        await api.ajouterQuestion(p.id, nouvelle.value);
        await dessiner();
      } catch (e) {
        erreur(e);
      }
    });

    // Aide à formuler : le modèle propose, l'utilisateur coche ce qu'il garde.
    const souci = h('textarea', { rows: 3, maxlength: 5000 });
    const propositions = h('div', { 'aria-live': 'polite' });
    const preparer = h('button', { type: 'button', class: 'secondaire' }, 'Proposer des questions');
    preparer.addEventListener('click', async () => {
      if (!souci.value.trim()) return dire('Écrivez d’abord ce qui vous préoccupe.');
      preparer.disabled = true;
      dire('Le modèle prépare des questions…');
      try {
        const qs = await api.preparerQuestions(souci.value);
        const cases = qs.map((q, i) => ({ q, c: h('input', { type: 'checkbox', id: `prop-${i}`, checked: true }) }));
        const garder = h('button', { type: 'button' }, 'Ajouter les questions cochées');
        garder.addEventListener('click', async () => {
          for (const { q, c } of cases) if (c.checked) await api.ajouterQuestion(p.id, q);
          dire('Questions ajoutées à la fiche.');
          await dessiner();
        });
        propositions.replaceChildren(
          h('p', {}, 'Cochez les questions à garder. Vous pourrez les modifier en les supprimant puis en les réécrivant.'),
          h('ul', { class: 'liste' }, ...cases.map(({ q, c }) => h('li', {}, c, h('label', { for: c.id }, q)))),
          garder,
        );
        dire(`${qs.length} questions proposées.`);
      } catch (e) {
        // Le repère d'urgence renvoie son message comme une erreur : on l'affiche en évidence.
        propositions.replaceChildren(h('p', { class: 'urgence', role: 'alert' }, String(e)));
      } finally {
        preparer.disabled = false;
      }
    });
    const aide = h('section', { class: 'carte ecran-seul', 'aria-labelledby': 'titre-preparer' },
      h('h3', { id: 'titre-preparer' }, 'Préparer mes questions'),
      champ('Ce qui vous préoccupe, avec vos mots', souci, 'Sauge propose des questions à poser. Il ne répond pas à votre place.'),
      preparer,
      propositions,
    );

    const imprimer = h('button', { type: 'button', class: 'ecran-seul' }, 'Imprimer la fiche');
    imprimer.addEventListener('click', () => window.print());
    zone.replaceChildren(h('div', { class: 'actions ecran-seul' }, imprimer), fiche, ajout, aide);
  }
  await dessiner();
  return zone;
}
