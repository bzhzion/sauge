import { api, type EtatCorpus } from '../api';
import { dire, erreur, h, titreSection } from '../ui';

const mo = (o: number) => `${(o / 1e6).toLocaleString('fr-FR', { maximumFractionDigits: 1 })} Mo`;

/** Version d'une base, « 2026.12.08.1259 », lisible : « 8 décembre 2026 ». */
function dateVersion(v: string): string {
  const [a, m, j] = v.split('.').map(Number);
  if (!a || !m || !j) return v;
  return new Date(a, m - 1, j).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long', year: 'numeric' });
}

function decrire(e: EtatCorpus): string {
  return `${e.fiches.toLocaleString('fr-FR')} fiches, version du ${dateVersion(e.version)}`
    + (e.telecharge ? ' (téléchargée).' : ' (intégrée à Sauge).');
}

/** Fiches vérifiées : ce que le modèle lit avant de répondre, et sa mise à jour. Le seul accès
 *  réseau part d'un clic de l'utilisateur, et ne transmet aucune donnée du foyer. */
export async function vueCorpus(): Promise<HTMLElement> {
  const etat = h('p', { 'aria-live': 'polite' }, decrire(await api.corpusEtat()));
  const verifier = h('button', { type: 'button' }, 'Rechercher une mise à jour');
  const installer = h('button', { type: 'button', hidden: true }, 'Télécharger');

  verifier.addEventListener('click', async () => {
    verifier.disabled = true;
    dire('Recherche d’une mise à jour…');
    try {
      const m = await api.corpusVerifier();
      if (!m) {
        dire('Les fiches sont à jour.');
      } else {
        installer.textContent = `Télécharger la version du ${dateVersion(m.version)} (${m.fiches.toLocaleString('fr-FR')} fiches, ${mo(m.taille)})`;
        installer.hidden = false;
        dire('Une mise à jour est disponible.');
      }
    } catch (e) {
      erreur(e);
    } finally {
      verifier.disabled = false;
    }
  });

  installer.addEventListener('click', async () => {
    installer.disabled = verifier.disabled = true;
    dire('Téléchargement et vérification des fiches…');
    try {
      const e = await api.corpusInstaller();
      etat.textContent = decrire(e);
      installer.hidden = true;
      dire('Fiches mises à jour et vérifiées.');
    } catch (e) {
      erreur(e);
    } finally {
      installer.disabled = verifier.disabled = false;
    }
  });

  return h('section', {},
    titreSection('Fiches vérifiées'),
    h('p', {}, 'Sauge répond à partir de fiches de santé tirées de sources publiques, traduites en français et relues. Le modèle n’explique rien de mémoire : sous chaque réponse, vous lisez les fiches qu’il a utilisées et leur source.'),
    h('div', { class: 'carte' },
      h('h3', {}, 'Fiches en service'),
      etat,
      h('p', { class: 'aide' }, 'La mise à jour télécharge seulement le fichier des fiches, signé par l’association BREIZHZION. Aucune question ni aucune donnée du foyer ne quitte l’ordinateur.'),
      h('div', { class: 'actions' }, verifier, installer),
    ),
  );
}
