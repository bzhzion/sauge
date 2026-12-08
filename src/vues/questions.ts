import { api, type Personne } from '../api';
import { champ, dire, erreur, h, titreSection } from '../ui';

/** Questions libres : explication d'un terme, d'un examen, d'un mot d'ordonnance. Le repère
 *  d'urgence passe avant le modèle (côté Rust) et remplace la réponse par les numéros d'urgence. */
export function vueQuestions(personnes: Personne[]): HTMLElement {
  const fil = h('div', { class: 'fil' });
  const question = h('textarea', { rows: 3, maxlength: 4000, required: true });
  const envoyer = h('button', { type: 'submit' }, 'Demander');
  const form = h('form', { class: 'formulaire' },
    champ('Votre question', question, 'Par exemple : « que veut dire TSH ? » ou « à quoi sert une échographie ? ». Sauge explique, il ne diagnostique pas.'),
    envoyer,
  );

  function garderPour(texte: string): HTMLElement | null {
    if (personnes.length === 0) return null;
    const choix = h('select', {}, ...personnes.map((p) => h('option', { value: String(p.id) }, p.nom)));
    const bouton = h('button', { type: 'button', class: 'secondaire' }, 'Ajouter à ses questions pour le médecin');
    bouton.addEventListener('click', async () => {
      try {
        await api.ajouterQuestion(Number(choix.value), texte);
        dire('Question ajoutée à la fiche de consultation.');
      } catch (e) {
        erreur(e);
      }
    });
    return h('div', { class: 'actions' }, champ('Personne', choix), bouton);
  }

  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    const texte = question.value.trim();
    if (!texte) return;
    envoyer.disabled = true;
    const reponse = h('div', { class: 'reponse', 'aria-busy': 'true' });
    const bloc = h('article', { class: 'echange' }, h('p', { class: 'demande' }, texte), reponse);
    fil.prepend(bloc);
    dire('Réponse en cours…');
    try {
      const r = await api.demander(texte, (t) => reponse.append(t));
      reponse.removeAttribute('aria-busy');
      if (r.type === 'Urgence') {
        reponse.className = 'urgence';
        reponse.setAttribute('role', 'alert');
        reponse.textContent = r.texte;
        dire('Urgence possible : le modèle n’a pas été interrogé.');
      } else {
        reponse.textContent = r.texte;
        if (r.sources.length > 0) {
          // Le texte vérifié lui-même, déplié à la demande : quoi que le modèle en dise,
          // l'utilisateur peut lire la fiche.
          bloc.append(h('div', { class: 'sources' },
            h('p', {}, 'Fiches vérifiées lues pour répondre (MedlinePlus, National Library of Medicine, traduites en français) :'),
            ...r.sources.map((s) => h('details', {},
              h('summary', {}, s.titre),
              h('div', { class: 'fiche' }, s.texte.replace(/^## .*\n/, '')),
              h('p', { class: 'aide' },
                h('a', { href: s.url }, 'Fiche d’origine en anglais'),
                `, mise à jour le ${new Date(s.mise_a_jour).toLocaleDateString('fr-FR')}.`)))));
        } else {
          bloc.append(h('p', { class: 'aide' }, 'Sauge n’a trouvé aucune fiche vérifiée pour cette question.'));
        }
        bloc.append(h('p', { class: 'aide' }, 'Réponse produite par un modèle : elle peut contenir des erreurs et ne remplace pas un professionnel de santé.'));
        const g = garderPour(texte);
        if (g) bloc.append(g);
        dire('Réponse terminée.');
      }
      question.value = '';
    } catch (e) {
      reponse.textContent = '';
      erreur(e);
    } finally {
      envoyer.disabled = false;
    }
  });

  return h('section', {}, titreSection('Poser une question'),
    h('p', {}, 'Les réponses restent sur cet ordinateur. En cas d’urgence, appelez le 15 ou le 112.'),
    form, fil);
}
