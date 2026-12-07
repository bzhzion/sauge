import { ask } from '@tauri-apps/plugin-dialog';
import { api, type Personne, type Valeur } from '../api';
import { dateLisible, dire, erreur, h, nombreFr } from '../ui';

const SVG = 'http://www.w3.org/2000/svg';
function s(tag: string, attrs: Record<string, string | number>): SVGElement {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}

/** Courbe d'une valeur. La bande grise est la plage imprimée par le laboratoire sur la
 *  dernière analyse, jamais une plage calculée par Sauge. Le tableau en dessous porte les
 *  mêmes données pour les lecteurs d'écran (la courbe est décorative pour eux). */
function courbe(serie: Valeur[]): SVGElement {
  const L = 560, H = 180, m = 36;
  const svg = s('svg', { viewBox: `0 0 ${L} ${H}`, class: 'courbe', 'aria-hidden': 'true', focusable: 'false' });
  const derniere = serie[serie.length - 1];
  const vals = serie.map((v) => v.valeur);
  const bornes = [derniere.ref_basse, derniere.ref_haute].filter((x): x is number => x !== null);
  let min = Math.min(...vals, ...bornes), max = Math.max(...vals, ...bornes);
  if (min === max) { min -= 1; max += 1; }
  const marge = (max - min) * 0.1;
  min -= marge; max += marge;
  const y = (v: number) => H - m / 2 - ((v - min) / (max - min)) * (H - m);
  const x = (i: number) => (serie.length === 1 ? L / 2 : m + (i / (serie.length - 1)) * (L - 2 * m));
  if (derniere.ref_basse !== null || derniere.ref_haute !== null) {
    const haut = y(derniere.ref_haute ?? max), bas = y(derniere.ref_basse ?? min);
    svg.append(s('rect', { x: m / 2, y: haut, width: L - m, height: Math.max(1, bas - haut), class: 'bande' }));
  }
  if (serie.length > 1) {
    svg.append(s('polyline', { points: serie.map((v, i) => `${x(i)},${y(v.valeur)}`).join(' '), class: 'trait' }));
  }
  serie.forEach((v, i) => {
    svg.append(s('circle', { cx: x(i), cy: y(v.valeur), r: 5, class: 'point' }));
    const t = s('text', { x: x(i), y: y(v.valeur) - 10, 'text-anchor': 'middle', class: 'etiquette-point' });
    t.textContent = nombreFr(v.valeur);
    svg.append(t);
  });
  return svg;
}

export async function ongletAnalyses(p: Personne): Promise<HTMLElement> {
  const zone = h('div', {});
  async function dessiner() {
    const valeurs = await api.valeurs(p.id);
    const series = new Map<string, Valeur[]>();
    for (const v of valeurs) series.set(v.code, [...(series.get(v.code) ?? []), v]);
    if (series.size === 0) {
      zone.replaceChildren(h('p', {}, 'Aucune valeur pour l’instant. Ajoutez une analyse dans l’onglet Documents, puis « Lire les valeurs ».'));
      return;
    }
    zone.replaceChildren(
      h('p', { class: 'aide' }, 'La bande grise est la plage de référence imprimée par le laboratoire sur la dernière analyse. Sauge ne dit pas si une valeur est normale : posez la question au médecin.'),
      ...[...series.values()].map((serie) => {
        serie.sort((a, b) => a.date.localeCompare(b.date));
        const d = serie[serie.length - 1];
        const ref = d.ref_basse !== null || d.ref_haute !== null
          ? `référence du laboratoire : ${d.ref_basse !== null ? nombreFr(d.ref_basse) : '…'} à ${d.ref_haute !== null ? nombreFr(d.ref_haute) : '…'} ${d.unite}`
          : 'pas de référence imprimée';
        return h('article', { class: 'carte serie' },
          h('h3', {}, `${d.libelle} (${d.unite})`),
          h('p', { class: 'meta' }, ref),
          courbe(serie),
          h('table', { class: 'tableau' },
            h('caption', { class: 'invisible' }, `Valeurs de ${d.libelle}`),
            h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Date'), h('th', { scope: 'col' }, 'Valeur'), h('th', { scope: 'col' }, 'Référence'), h('th', { scope: 'col' }, h('span', { class: 'invisible' }, 'Action')))),
            h('tbody', {}, ...serie.slice().reverse().map((v) => {
              const suppr = h('button', { type: 'button', class: 'lien', 'aria-label': `Supprimer la valeur du ${dateLisible(v.date)}` }, 'Supprimer');
              suppr.addEventListener('click', async () => {
                if (!(await ask(`Supprimer la valeur ${nombreFr(v.valeur)} ${v.unite} du ${dateLisible(v.date)} ?`, { kind: 'warning', okLabel: 'Supprimer', cancelLabel: 'Annuler' }))) return;
                try {
                  await api.supprimerValeur(v.id as number);
                  dire('Valeur supprimée.');
                  await dessiner();
                } catch (e) {
                  erreur(e);
                }
              });
              return h('tr', {},
                h('td', {}, dateLisible(v.date)),
                h('td', {}, `${nombreFr(v.valeur)} ${v.unite}`),
                h('td', {}, v.ref_basse !== null || v.ref_haute !== null ? `${nombreFr(v.ref_basse) || '…'} à ${nombreFr(v.ref_haute) || '…'}` : 'aucune'),
                h('td', {}, suppr),
              );
            })),
          ),
        );
      }),
    );
  }
  await dessiner();
  return zone;
}
