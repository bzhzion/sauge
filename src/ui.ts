// Petits outils d'interface. Tout texte passe par textContent : rien de ce qui vient du modèle
// ou d'un document n'est jamais interprété comme du HTML.

type Enfant = Node | string | null | undefined | false;
type Props = Record<string, string | number | boolean | ((ev: Event) => void) | undefined>;

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Props = {}, ...enfants: Enfant[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [cle, val] of Object.entries(props)) {
    if (val === undefined || val === false) continue;
    if (typeof val === 'function') e.addEventListener(cle.replace(/^on/, ''), val);
    else if (cle === 'class') e.className = String(val);
    else if (cle in e && cle !== 'list') (e as unknown as Record<string, unknown>)[cle] = val;
    else e.setAttribute(cle, val === true ? '' : String(val));
  }
  for (const c of enfants) if (c) e.append(c);
  return e;
}

const zoneMessage = () => document.getElementById('message') as HTMLParagraphElement;

/** Message d'état, annoncé aux lecteurs d'écran (role=status). */
export function dire(texte: string) {
  zoneMessage().textContent = texte;
}

export function erreur(e: unknown) {
  dire(`Erreur : ${String(e)}`);
}

export const aujourdhui = () => {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

/** « 2026-11-02 » devient « 2 nov. 2026 ». */
export function dateLisible(iso: string | null | undefined): string {
  if (!iso) return 'sans date';
  const [a, m, j] = iso.split('-').map(Number);
  return new Date(a, m - 1, j).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric' });
}

export const nombreFr = (x: number | null | undefined) =>
  x === null || x === undefined ? '' : x.toLocaleString('fr-FR', { maximumFractionDigits: 3 });

/** Lit « 5,4 » comme « 5.4 ». */
export function lireNombre(t: string): number | null {
  const n = Number(t.replace(',', '.').trim());
  return t.trim() === '' || Number.isNaN(n) ? null : n;
}

/** Champ étiqueté : l'étiquette est toujours liée au champ (WCAG 1.3.1, 3.3.2). */
let idChamp = 0;
export function champ(libelle: string, controle: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement, aide?: string) {
  const id = `champ-${++idChamp}`;
  controle.id = id;
  const enfants: Enfant[] = [h('label', { for: id }, libelle), controle];
  if (aide) {
    const idAide = `${id}-aide`;
    controle.setAttribute('aria-describedby', idAide);
    enfants.push(h('p', { class: 'aide', id: idAide }, aide));
  }
  return h('div', { class: 'champ' }, ...enfants);
}

export function titreSection(texte: string) {
  const t = h('h2', { tabindex: -1 }, texte);
  return t;
}

/** Donne le focus au titre de la vue qui vient d'apparaître, pour le clavier et les lecteurs d'écran. */
export function focaliser(conteneur: HTMLElement) {
  conteneur.querySelector<HTMLElement>('h2')?.focus();
}
