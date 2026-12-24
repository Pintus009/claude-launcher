// Linee: un colore e una sigla di due lettere per ogni progetto, come nella segnaletica della metro.
// Il colore si salva in projects.json (projects[i].line); la sigla si ricava dal nome.
import type { Project } from './api';

/** color: segni piccoli e pulsanti, con sopra `on`. chiaro e scuro: la fascia nei due temi. scheda: quella di Windows Terminal.
 *  Fasce e schede hanno quasi la stessa luminosità in ogni linea, così nessuna stacca più delle altre; le tinte vicine si separano con la saturazione. */
export type Line = { id: string; name: string; color: string; on: string; chiaro: string; scuro: string; scheda: string };

const WHITE = '#ffffff', INK = '#191c1f';
/** In ordine di assegnazione: i progetti più usati prendono i primi. */
export const LINES: Line[] = [
  { id: 'rosso', name: 'Rosso', color: '#ce2434', on: WHITE, chiaro: '#f9cdca', scuro: '#5c2d2c', scheda: '#793a3a' },
  { id: 'verde', name: 'Verde', color: '#00794a', on: WHITE, chiaro: '#c5e2cf', scuro: '#224631', scheda: '#2b5b40' },
  { id: 'giallo', name: 'Giallo', color: '#d9aa45', on: INK, chiaro: '#f0e0b8', scuro: '#553e13', scheda: '#6d4f19' },
  { id: 'blu', name: 'Blu', color: '#2f62c0', on: WHITE, chiaro: '#c9dafb', scuro: '#2a3c61', scheda: '#374e80' },
  { id: 'lilla', name: 'Lilla', color: '#7f55ab', on: WHITE, chiaro: '#dfd3f0', scuro: '#443555', scheda: '#594570' },
  { id: 'petrolio', name: 'Petrolio', color: '#007178', on: WHITE, chiaro: '#bde1e4', scuro: '#134549', scheda: '#145a5f' },
  { id: 'magenta', name: 'Magenta', color: '#b32d79', on: WHITE, chiaro: '#f1cdde', scuro: '#552f43', scheda: '#703c58' },
  { id: 'bruno', name: 'Bruno', color: '#8a5528', on: WHITE, chiaro: '#e5cdc0', scuro: '#4a3122', scheda: '#63422d' },
  { id: 'ardesia', name: 'Ardesia', color: '#566776', on: WHITE, chiaro: '#d3dae1', scuro: '#363e45', scheda: '#46515b' },
];
const NONE = LINES[LINES.length - 1];

const byId = (id: unknown) => LINES.find((l) => l.id === id);
export const lineOf = (p: Project | null | undefined): Line => byId(p?.line) ?? NONE;

/** Dà una linea a chi non ce l'ha, partendo dalle meno usate. Ritorna percorso -> linea, vuoto se non manca niente. */
export function missingLines(projects: Project[]): Record<string, string> {
  const used = new Map(LINES.map((l) => [l.id, 0]));
  for (const p of projects) if (byId(p.line)) used.set(p.line as string, used.get(p.line as string)! + 1);
  const out: Record<string, string> = {};
  for (const p of projects) {
    if (byId(p.line)) continue;
    const l = LINES.reduce((a, b) => (used.get(b.id)! < used.get(a.id)! ? b : a));
    used.set(l.id, used.get(l.id)! + 1);
    out[p.path] = l.id;
  }
  return out;
}

/** "Serra automatica" -> SA, "ricettario" -> RI, "K9 Mini Robot" -> K9. */
function candidates(name: string): string[] {
  const words = name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  const w = words[0] ?? '?';
  const out: string[] = [];
  if (/^\p{L}\p{N}/u.test(w)) out.push(w.slice(0, 2));
  if (words[1]) out.push(w[0] + words[1][0]);
  const rest = [...w.slice(1)];
  out.push(...rest.map((c) => w[0] + c));
  for (let i = 1; i < 10; i++) out.push(w[0] + i);
  return out;
}

/** Sigle uniche, nell'ordine di projects.json: non cambiano quando cambia l'ordine sullo schermo. */
export function codes(projects: Project[]): Map<string, string> {
  const taken = new Set<string>();
  const out = new Map<string, string>();
  for (const p of projects) {
    const list = candidates(p.name);
    const c = list.find((x) => !taken.has(x)) ?? list[0];
    taken.add(c);
    out.set(p.path, c);
  }
  return out;
}
