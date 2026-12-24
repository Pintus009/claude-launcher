// Animazioni: finite, la pagina è identica a quella senza movimento, niente resta a metà e i clic a raffica non rompono nulla.
// Uso, con `npx vite --port 1420` acceso: node scripts/prove/moto.mjs
import { browser, sleep } from './cdp.mjs';
const b = await browser(); let bad = 0, tot = 0;
const ok = (n, v, x) => { tot++; if (!v) bad++; console.log(v ? 'ok ' : 'NO ', n, v ? '' : JSON.stringify(x ?? '').slice(0, 700)); };
const T = (t) => `([...document.querySelectorAll('button')].find(e=>e.offsetParent&&e.textContent.trim().startsWith(${JSON.stringify(t)})))`;
const P = (t) => `([...document.querySelectorAll('.proj-btn')].find(e=>e.textContent.includes(${JSON.stringify(t)})))`;
/** Posizione, misura, colori e taglio di ogni elemento visibile, e ciò che le animazioni lasciano in giro. */
const STATE = `(()=>{const out=[];for(const e of document.querySelectorAll('body *')){if(!(e instanceof HTMLElement)||!e.getClientRects().length||e.matches('.busy .stop-i, .wait i, .lim-r'))continue;const r=e.getBoundingClientRect(),s=getComputedStyle(e);out.push([e.tagName+'.'+String(e.className).replace(' entra','')+' '+(e.children.length?'':e.textContent.slice(0,20)),Math.round(r.x*2)/2,Math.round(r.y*2)/2,Math.round(r.width*2)/2,Math.round(r.height*2)/2,s.color,s.backgroundColor,s.opacity].join('|'))}return out})()`;
const LEFT = `[...document.querySelectorAll('.treno,.tab-r,.binario,.anello,[data-gira]')].map(e=>e.className)`;
const RUN = `document.getAnimations().filter(a=>a.playState==='running'&&a.effect.getComputedTiming().iterations!==Infinity).map(a=>(a.animationName||a.transitionProperty||a.id||'waapi')+' '+(a.effect.target?.className??'')+(a.effect.pseudoElement??''))`;
const PAUSED = `document.getAnimations().filter(a=>a.playState==='paused').length`;
const VIEWS = {
  'apertura': [],
  'cambio progetto': [P('Fatture')],
  'cambio progetto e ritorno': [P('Fatture'), P('Meteo'), P('ricettario')],
  'impostazioni': [T('Impostazioni')],
  'guida': [T('Guida')],
  'ritorno al progetto': [T('Impostazioni'), P('Meteo')],
  'modello e sforzo': [`document.querySelector('.seg input[value=haiku]')`, `document.querySelector('.stops input')`, `document.querySelector('.launch .switch input')`],
  "scheda All'avvio": [T("All'avvio")],
  'categoria aperta': [T("All'avvio"), T('Plugin')],
  'categoria aperta e richiusa': [T("All'avvio"), T('Plugin'), T('Plugin')],
  'voce spenta': [T("All'avvio"), `document.querySelector('.ld .switch input')`],
  'comandi': [T('Comandi')],
  'mostra altre': [T('Mostra altre')],
  'archiviate': [T('Mostra archiviate')],
  'archiviate e via': [T('Mostra archiviate'), T('Nascondi archiviate')],
  'finestra': [T('Nuovo progetto')],
  'finestra chiusa': [T('Nuovo progetto'), T('Annulla')],
  'menu': [{ sel: P('Meteo'), button: 'right' }],
  'progetto fissato': [{ sel: P('Meteo'), button: 'right' }, T('Fissa in alto')],
};
const wrap = (x) => (typeof x === 'string' ? { sel: x.startsWith('(') ? x : `(${x})` } : x);
const run = async (reduced, steps, wait, opt = {}) => {
  const p = await b.page({ reduced, font: 'archivo', ...opt });
  for (const s of steps.map(wrap)) await p.click(s.sel, { ...s, wait });
  await p.c('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 700, y: 20 });
  await sleep(reduced ? 200 : 1500);
  return p;
};
// una pagina alla volta: in quelle dietro il browser ferma il tempo delle animazioni
for (const n of Object.keys(VIEWS)) {
  // i clic arrivano fitti, a metà del movimento di prima
  const z = await run(true, VIEWS[n], 90), y = await z.js(STATE); await z.close();
  const a = await run(false, VIEWS[n], 90), x = await a.js(STATE), diff = x.filter((l) => !y.includes(l)).concat(y.filter((l) => !x.includes(l)).map((l) => 'fermo: ' + l));
  ok(`${n}: fermo e in moto finiscono uguali`, !diff.length, diff.slice(0, 6));
  const left = await a.js(LEFT), going = await a.js(RUN);
  ok(`${n}: niente resta a metà`, !left.length && !going.length && !(await a.js(PAUSED)), [left, going]);
  ok(`${n}: nessun errore`, !a.errors.length && !z.errors.length, [a.errors, z.errors]);
  await a.close();
}
{ // raffica: venti cambi di progetto senza aspettare
  const p = await b.page({ reduced: false }); const list = ['Fatture', 'Meteo', 'Serra', 'quaderno', 'Dispense'];
  for (let i = 0; i < 20; i++) await p.click(P(list[i % 5]), { wait: 15 });
  ok('raffica: treni in viaggio insieme', (await p.js(`document.querySelectorAll('.treno').length`)) <= 20);
  await sleep(1500);
  ok('raffica: tutto rientra', !(await p.js(LEFT)).length && !(await p.js(RUN)).length && (await p.js(`document.querySelector('.band h1').textContent`)) === 'Dispense', [await p.js(LEFT), await p.js(RUN)]);
  await p.close();
}
{ // spegnendo le animazioni dalle Impostazioni non si muove più niente, e viceversa
  const p = await b.page({ reduced: true, v: { ui: { motion: 'on' } } });
  await sleep(1700); await p.click(P('Fatture'), { wait: 60 });
  ok('Sempre vince su Windows', (await p.js(`document.querySelectorAll('.treno').length`)) > 0); await p.close();
  const q = await b.page({ reduced: false, v: { ui: { motion: 'off' } } });
  await q.click(P('Fatture'), { wait: 60 });
  ok('Mai vince su Windows', !(await q.js(LEFT)).length && !(await q.js(RUN)).length, [await q.js(LEFT), await q.js(RUN)]); await q.close();
}
{ // da tastiera menu e finestre sono immediati
  const p = await b.page({ reduced: false });
  await p.click(T('Nuovo progetto'), { wait: 700 }); await p.key('Escape', { wait: 30 });
  ok('Esc chiude subito', !(await p.js(`[...document.querySelectorAll('dialog')].some(d=>d.getClientRects().length)`)));
  await p.close();
}
{ // i lettori di schermo leggono il testo vero, mai la copia che gira
  const p = await b.page({ reduced: false });
  await p.click(P('Fatture'), { wait: 60 });
  ok('il tabellone non raddoppia il testo', (await p.js(`document.querySelector('.band h1').textContent`)) === 'Fatture'); await p.close();
}
{ // un tasto e poi un clic: niente rifà la sua entrata, il clic arriva
  const p = await b.page({ reduced: false, v: { live: false } });
  await p.click(T('Nuovo progetto'), { wait: 800 }); await p.type('mio'); await p.key('a'); await p.click('dialog[open] h2', { wait: 60 });
  ok('le porte non si richiudono', !(await p.js(RUN)).some((x) => x.startsWith('porta')), await p.js(RUN));
  await p.key('Escape', { wait: 400 });
  await p.click(T("All'avvio"), { wait: 700 }); await p.click(T('Sessioni'), { wait: 700 }); await p.key('Tab');
  await p.click("(document.querySelectorAll('.stop .btn')[3])", { wait: 60 });
  ok('Riprendi parte dopo un tasto', (await p.js('window.__launches?.length')) === 1 && !(await p.js(RUN)).some((x) => x.startsWith('da-')));
  await p.close();
}
{ // tutto si preme mentre arriva
  const at = (sel) => `(()=>{const e=${sel};if(!e)return 'manca';const r=e.getBoundingClientRect(),h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return e===h||e.contains(h)||h?.closest('label')===e.closest('label')&&!!e.closest('label')?'':(h?.className||h?.tagName||'fuori')})()`;
  for (const [n, via, list] of [['Impostazioni', T('Impostazioni'), [T('Cambia'), "document.querySelector('.set select')"]], ['progetto', P('Fatture'), ["document.querySelectorAll('.stop .btn')[3]", "document.querySelectorAll('.stop .btn')[8]", "document.querySelector('.go-new')"]], ["All'avvio", T("All'avvio"), ["document.querySelector('.ld .switch input')"]]]) {
    const p = await b.page({ reduced: false }); await p.click(via, { wait: 60 });
    const r = []; for (const x of list) r.push(await p.js(at(x)));
    ok(`${n}: i comandi si premono subito`, r.every((x) => !x), r); await p.close();
  }
}
{ // il segno della scelta segue la scelta anche quando si sposta da sola
  const off = (box, sel) => `(()=>{const b=document.querySelector('${box}'),a=b.querySelector('.pill').getBoundingClientRect(),z=b.querySelector('${sel}').getBoundingClientRect();return Math.round(Math.abs(a.x-z.x)+Math.abs(a.y-z.y)+Math.abs(a.width-z.width))})()`;
  const p = await b.page({ reduced: false }); await p.click(T('Comandi'), { wait: 700 });
  await p.js("document.querySelector('[data-tab=sessions] .tab-n').textContent='123456'"); await sleep(300);
  ok('scheda: il tratto segue', (await p.js(off('.tabs', '[aria-selected=true]'))) <= 1); await p.close();
  const q = await b.page({ reduced: false }); await q.click(P('Fatture'), { wait: 700 }); await q.click(P('Fatture'), { button: 'right', wait: 500 }); await q.click(T('Fissa in alto'), { wait: 1200 });
  ok('barra: il riquadro segue il progetto fissato', (await q.js(off('.projs-w', '.proj.sel'))) <= 1); await q.close();
}
{ // aperta, chiusa e riaperta sul filo della chiusura: la categoria non resta vuota
  const p = await b.page({ reduced: false }); await p.click(T("All'avvio"), { wait: 700 }); const bad = [];
  for (const ms of [120, 170, 185, 195, 205, 215, 230]) {
    await p.click(T('Plugin'), { wait: 600 }); await p.click(T('Plugin'), { wait: ms }); await p.click(T('Plugin'), { wait: 600 });
    if ((await p.js(`(()=>{const e=${T('Plugin')};return document.getElementById(e.getAttribute('aria-controls'))?.offsetHeight??0})()`)) < 40) bad.push(ms);
    await p.click(T('Plugin'), { wait: 600 });
  }
  ok('categoria riaperta: mai vuota', !bad.length, bad); await p.close();
}
{ // menu in fondo: si srotola dal basso, senza barre
  const p = await b.page({ reduced: false }); await p.click(P('Portfolio'), { button: 'right', wait: 30 });
  const [clip, su, bar] = await p.js("(()=>{const m=document.querySelector('.menu');return [getComputedStyle(m).clipPath,'su' in m.dataset,getComputedStyle(m).overflowY]})()");
  ok('menu verso l\'alto dal lato giusto', su && !/^inset\(0px 0px [1-9]/.test(clip) && bar === 'clip', [clip, su, bar]); await p.close();
}
{ // ferma, con una sessione che lavora, la pagina non rifà mai il layout
  const p = await b.page({ reduced: false }); await sleep(1500); await p.c('Performance.enable');
  const get = async () => (await p.c('Performance.getMetrics')).metrics.find((x) => x.name === 'LayoutCount').value;
  const a = await get(); await sleep(3000); const n = (await get()) - a;
  ok('a riposo nessun layout', n <= 4, n); await p.close();
}
console.log(`${tot - bad} controlli su ${tot} riusciti`);
await b.close(); process.exit(bad ? 1 : 0);
