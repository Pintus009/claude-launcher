// Contrasti dell'app, letti da tokens.css, app.css e lines.ts: testi 4,5 (WCAG AA), linee, barre e bordi 3, grigi vicini 1,2. Uso: node scripts/contrasto.mjs
import { readFileSync } from 'node:fs';
const read = (f) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
const css = read('styles/tokens.css');
const T = { chiaro: {}, scuro: {} };
for (const [, k, a, b] of css.matchAll(/--([\w-]+): light-dark\((#\w{6}), (#\w{6})\)/g)) { T.chiaro[k] = a; T.scuro[k] = b; }
const LINES = [...read('lib/lines.ts').matchAll(/id: '(\w+)'.*?color: '(#\w{6})', on: (\w+), chiaro: '(#\w{6})', scuro: '(#\w{6})', scheda: '(#\w{6})'/g)].map(([, id, color, on, chiaro, scuro, scheda]) => ({ id, color, on: on === 'INK' ? '#191c1f' : '#ffffff', chiaro, scuro, scheda }));
if (Object.keys(T.chiaro).length < 12 || LINES.length !== 9) throw new Error('colori non trovati');

const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const gam = (c) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
const lum = (h) => { const [r, g, b] = rgb(h).map(lin); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
/** color-mix(in oklab, a p%, b) come lo calcola il browser. */
const lab = (h) => { const [r, g, b] = rgb(h).map(lin); const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b); return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s]; };
const hex = ([L, a, b]) => { const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3; return '#' + [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s].map((c) => Math.round(Math.max(0, Math.min(1, gam(c))) * 255).toString(16).padStart(2, '0')).join(''); };
const mix = (a, p, b) => { const x = lab(a), y = lab(b); return hex(x.map((v, i) => v * p + y[i] * (1 - p))); };

/** Quota della linea in --tratto (app.css) e nel pulsante sotto il mouse. */
const app = read('styles/app.css');
const one = (re) => { const m = re.exec(app); if (!m) throw new Error('non trovato in app.css: ' + re); return m.slice(1).map((x) => x / 100); };
const [TC, TS] = one(/--tratto: light-dark\(color-mix\(in oklab, var\(--linea\) (\d+)%, #000\), color-mix\(in oklab, var\(--linea\) (\d+)%, #fff\)\)/);
const [RIGA] = one(/\.projs-w > \.pill \{ background: light-dark\(color-mix\(in oklab, var\(--fascia\) (\d+)%, #000\), var\(--fascia\)\)/);
if (!app.includes('.btn.primary:not([aria-disabled=true]):hover')) throw new Error('il pulsante spento cambia colore sotto il mouse');

const rows = [];
const need = (min, name, fg, bg) => rows.push({ name, r: ratio(fg, bg), min });
for (const [tema, t] of Object.entries(T)) {
  const n = (s) => `${tema}: ${s}`;
  for (const f of ['sfondo', 'lato', 'piano', 'piano-su', 'sopra', 'lato-su', 'lato-scelta']) for (const c of ['testo', 'testo-2']) need(4.5, n(`${c} su ${f}`), t[c], t[f]);
  for (const f of ['sfondo', 'lato', 'piano', 'piano-su']) need(4.5, n(`avviso su ${f}`), t.avviso, t[f]);
  for (const f of ['sfondo', 'sopra']) need(4.5, n(`critico su ${f}`), t.critico, t[f]);
  need(4.5, n('valore scelto'), t.sfondo, t.testo);
  need(4.5, n('avviso di errore'), t.sfondo, t.critico);
  for (const f of ['sfondo', 'lato', 'sopra']) need(3, n(`bordo dei campi su ${f}`), t['bordo-campo'], t[f]);
  for (const f of ['sfondo', 'lato', 'piano', 'sopra']) need(3, n(`fuoco su ${f}`), t.testo, t[f]);
  need(3, n('voce attiva dei menu'), t.testo, t['piano-su']);
  // grigi che si toccano, a riposo e sotto il mouse
  for (const [a, b] of [['sfondo', 'lato'], ['sfondo', 'piano'], ['piano', 'piano-su'], ['sopra', 'piano-su'], ['lato', 'lato-su'], ['lato-su', 'lato-scelta']]) need(1.2, n(`grigi ${a} e ${b}`), t[a], t[b]);
  for (const s of ['ocra', 'critico', 'testo-2']) for (const f of ['sfondo', 'piano-su']) need(3, n(`barra dei limiti ${s} su ${f}`), t[s], t[f]);
  need(3, n('bordo dei campioni nel menu'), t['bordo-campo'], t.sopra);
  for (const l of LINES) {
    const tratto = tema === 'scuro' ? mix(l.color, TS, '#ffffff') : mix(l.color, TC, '#000000');
    for (const f of ['sfondo', 'piano']) need(3, n(`tratto ${l.id} su ${f}`), tratto, t[f]);
    { const riga = tema === 'scuro' ? l.scuro : mix(l.chiaro, RIGA, '#000000'); need(4.5, n(`riga scelta, linea ${l.id}`), t.testo, riga); need(1.2, n(`riga scelta ${l.id} sulla barra`), riga, t.lato); }
    need(3, n(`scheda scelta, linea ${l.id}`), tema === 'scuro' ? mix(l.color, 0.72, '#ffffff') : mix(l.color, 0.78, '#000000'), t.sfondo);
  }
}
for (const l of LINES) { need(4.5, `testo sulla linea ${l.id}`, l.on, l.color); need(4.5, `testo sulla linea ${l.id}, mouse sopra`, l.on, mix(l.color, 0.86, '#000000')); }
/** Le due linee più simili (distanza OKLab): sotto 0,025 la fascia non distingue più i progetti. */
const closest = (items, key) => { let best = { d: Infinity }; items.forEach((a, i) => items.slice(i + 1).forEach((b) => { const x = lab(a[key]), y = lab(b[key]), d = Math.hypot(...x.map((v, k) => v - y[k])); if (d < best.d) best = { d, name: `${a.id} e ${b.id}` }; })); return best; };
for (const [k, min] of [['chiaro', 0.025], ['scuro', 0.035], ['scheda', 0.045]]) { const c = closest(LINES, k); rows.push({ name: `linee simili (${k}): ${c.name}`, r: c.d, min }); }
// fascia e scheda: si leggono, si riconoscono e non abbagliano (stacco dal fondo tra 1,2 e un massimo)
const calm = (max, name, a, b) => { need(1.2, name, a, b); rows.push({ name: name + ', stacco massimo', r: max / ratio(a, b), min: 1 }); };
for (const l of LINES) {
  for (const [tema, t] of Object.entries(T)) { need(4.5, `${tema}: nome sulla fascia ${l.id}`, t.testo, l[tema]); calm(1.6, `${tema}: fascia ${l.id} sullo sfondo`, l[tema], t.sfondo); }
  need(4.5, `titolo della scheda ${l.id}`, '#ffffff', l.scheda); calm(2.6, `scheda ${l.id} sul terminale`, l.scheda, '#0e1015');
}
const bad = rows.filter((x) => x.r < x.min);
for (const x of bad) console.log(`FAIL ${x.name}: ${x.r.toFixed(2)} (minimo ${x.min})`);
const low = rows.filter((x) => x.min === 4.5).sort((a, b) => a.r - b.r)[0];
console.log(`${rows.length - bad.length} coppie su ${rows.length} a norma; testo più basso ${low.r.toFixed(2)} (${low.name})`);
process.exit(bad.length ? 1 : 0);
