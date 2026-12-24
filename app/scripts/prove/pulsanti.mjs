// Preme ogni pulsante, scheda, interruttore e scelta di ogni vista, uno per pagina nuova: deve succedere qualcosa e senza errori.
// Controlla anche che pagina e backend conoscano gli stessi comandi. Uso, con "npx vite --port 1420" acceso: node scripts/prove/pulsanti.mjs
import { readFileSync } from 'node:fs';
import { browser, sleep } from './cdp.mjs';
const src = (f) => readFileSync(new URL('../../' + f, import.meta.url), 'utf8');
let bad = 0, n = 0;
const no = (t, x = '') => { bad++; console.log('NO ', t, x); };

// ---------- comandi ----------
const rust = src('src-tauri/src/lib.rs') + src('src-tauri/src/update.rs') + src('src-tauri/src/prepara.rs') + src('src-tauri/src/barra.rs');
const reg = new Set(/generate_handler!\[([^\]]+)\]/.exec(rust)[1].split(',').map((x) => x.trim().split('::').pop()).filter(Boolean));
const asked = new Map([...src('src/lib/api.ts').matchAll(/invoke<.*?>\('(\w+)'(?:, \{([^}]*)\})?\)/g)].map((m) => [m[1], (m[2] ?? '').split(',').map((x) => x.split(':')[0].trim()).filter(Boolean)]));
const mock = src('scripts/prove/mock.js');
for (const [c, args] of asked) {
  if (!reg.has(c)) no('comando chiesto ma non registrato', c);
  if (!new RegExp('\\b' + c + ':').test(mock)) no('comando senza risposta finta', c);
  const sig = new RegExp('fn ' + c + '\\(([^)]*)\\)').exec(rust)?.[1] ?? '';
  const want = sig.split(/,(?![^<]*>)/).filter((x) => x.trim() && !/AppHandle|Window/.test(x)).map((x) => x.split(':')[0].trim());
  if (want.join() !== args.join()) no('parametri diversi per ' + c, want + ' / ' + args);
}
for (const c of reg) if (!asked.has(c)) no('comando registrato e mai usato', c);
console.log(asked.size + ' comandi confrontati');

// ---------- pulsanti ----------
const b = await browser();
const btn = (t, where = '') => '([...document.querySelectorAll("' + where + ' button")].find(e=>e.offsetParent&&e.textContent.trim().startsWith(' + JSON.stringify(t) + ')))';
const menu = (sel) => async (p) => { await p.click(sel, { button: 'right' }); };
const gone = [{ kind: 'model', value: 'fable', why: 'Prova' }, { kind: 'speed', value: 'fast', why: 'Prova' }];
const VIEWS = {
  'progetto': [{}],
  'progetto senza Fast e Fable': [{ v: { modes: gone, accounts: true } }],
  'finestra stretta': [{ w: 900, h: 600 }],
  'tutte le sessioni': [{ v: { live: false } }, async (p) => { await p.click(btn('Mostra altre')); }],
  'ricerca nelle sessioni': [{ v: { live: false } }, async (p) => { await p.click('.sessions .field'); await p.type('hook'); }],
  'risultati della ricerca': [{ v: { live: false } }, async (p) => { await p.click('.sessions .field'); await p.type('hook'); await p.key('Enter', { wait: 250 }); }],
  'all\'avvio': [{ h: 1800 }, async (p) => { await p.click('[data-tab="startup"]'); await p.js('document.querySelectorAll(".cat-h[aria-expanded=false]").forEach(e=>e.click())'); await sleep(80); await p.js('document.querySelector(".ld .switch input").click()'); await sleep(80); }],
  'comandi': [{}, async (p) => { await p.click('[data-tab="commands"]'); }],
  'menu del progetto': [{}, menu('.proj:nth-child(4) .proj-btn')],
  'menu della sessione': [{ v: { live: false } }, menu('.stop:nth-child(2) .stop-t')],
  'menu della sessione aperta': [{}, menu('.stop.live .stop-t')],
  'impostazioni': [{ h: 1600, v: { accounts: true, hidden: true, modes: gone } }, async (p) => { await p.click(btn('Impostazioni')); await p.click('.set-hidden summary', { wait: 200 }); }],
  ...Object.fromEntries(['pronto', 'bloccato', 'vecchio', 'mano'].map((agg) => ['aggiornamenti, ' + agg, [{ h: 1600, v: { agg } }, async (p) => { await p.click(btn('Impostazioni'), { wait: 200 }); }]])),
  'impostazioni senza Claude Code': [{ h: 1200, v: { noclaude: true } }, async (p) => { await p.click(btn('Impostazioni'), { wait: 200 }); }],
  'guida': [{}, async (p) => { await p.click(btn('Guida')); }],
  'guida, comandi': [{}, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="cmds"]', { wait: 300 }); }],
  'guida, terminale': [{}, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="cmds"]', { wait: 300 }); await p.click(btn('Terminale'), { wait: 200 }); }],
  'guida, modelli gratuiti': [{ h: 1200 }, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="models"]', { wait: 300 }); }],
  'guida, senza FreeLLMAPI': [{ h: 1200, v: { nollm: true } }, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="models"]', { wait: 300 }); }],
  'prepara questo PC': [{ h: 1700, v: { ui: { prepare: 'open' }, nowinget: true } }, async () => { await sleep(200); }],
  'prepara, al lavoro': [{ h: 1700, v: { ui: { prepare: 'open' }, prep: 'meta' } }, async () => { await sleep(200); }],
  'nuovo progetto': [{}, async (p) => { await p.click(btn('Nuovo progetto'), { wait: 350 }); await p.type('prova'); }],
  'nuovo progetto, cartella che c\'è': [{}, async (p) => { await p.click(btn('Nuovo progetto'), { wait: 350 }); await p.type('vecchio'); }],
  'aggiungi account': [{}, async (p) => { await p.click(btn('Impostazioni')); await p.click(btn('Aggiungi account'), { wait: 350 }); await p.type('scuola'); }],
  'conferma': [{ v: { accounts: true } }, async (p) => { await p.click(btn('Impostazioni')); await p.click(btn('Rimuovi'), { wait: 350 }); }],
  'sessione lunga': [{ v: { live: false } }, async (p) => { await p.click('.stop:nth-child(3) .btn', { wait: 350 }); }],
  'sessione già aperta': [{ v: { ui: { opened: {} } } }, async (p) => { await p.click('.go-last', { wait: 350 }); }],
  'avviso di errore': [{ v: { launcherr: true } }, async (p) => { await p.click('.go-new', { wait: 900 }); }],
  'nessun progetto': [{ v: { empty: true } }],
  'Claude Code mancante': [{ v: { noclaude: true } }],
  'dati illeggibili': [{ v: { fatal: true } }],
};
// ciò che si può premere adesso: dentro la finestra o il menu aperti, se ci sono; di righe uguali basta la prima
const LIST = `(()=>{
  const box=document.querySelector('dialog[open]')||document.querySelector('.menu:popover-open')||document;
  const seen=new Set(),out=[];window.__el=[];
  for(const e of box.querySelectorAll('button,summary,input:not([type=search],[type=number],:not([type])),.side-grip')){
    if(!e.getClientRects().length||e.disabled||e.getAttribute('aria-disabled')==='true')continue;
    if(e.type==='radio'&&e.checked||e.getAttribute('aria-selected')==='true'||e.getAttribute('aria-pressed')==='true'||e.getAttribute('aria-current')==='page')continue;
    const name=(e.getAttribute('aria-label')||e.labels?.[0]?.textContent||e.textContent).trim().replace(/\\s+/g,' ');
    const row=e.closest('.proj,.stop,.cmd,.wk-list li,.wk-table tr,.live-btn');
    const k=row?(row.className.replace(/ (sel|gap)/g,'')+'|'+e.className+'|'+e.textContent.trim().slice(0,row.matches('.proj,.live-btn')?0:9)):e.className+'|'+name;
    if(seen.has(k))continue;seen.add(k);window.__el.push(e);out.push(name.slice(0,60)||e.className);
  }return out})()`;
const NOISE = ['modes', 'plan_limits', 'summaries', 'list_sessions', 'project_info', 'warnings', 'paint_caption'];
const open = async ([o, prep]) => { const p = await b.page({ ...o, ...(o.v?.fatal ? { ready: '!!document.querySelector(".fatal")' } : {}) }); await prep?.(p); await sleep(60); return p; };
// la barra dei progetti è uguale ovunque: si prova in una vista sola
const jobs = [];
await Promise.all(Object.entries(VIEWS).map(async ([view, def]) => {
  try { const p = await open(def); const names = await p.js(LIST), side = await p.js('window.__el.map(e=>!!e.closest(".side"))'); if (!names.length) no(view, 'niente da premere'); names.forEach((name, i) => { if (name && (view === 'progetto' || !side[i])) jobs.push([view, def, i, name]); }); await p.close(); } catch (e) { no(view, e.message.slice(0, 200)); }
}));
const total = jobs.length;
const work = async () => { while (jobs.length) {
  const [view, def, i, name] = jobs.shift(); n++;
  try {
    const p = await open(def);
    await p.js(LIST);
    await p.js('window.__c0=window.__calls.length;window.__on=window.__el[' + i + '].checked;window.__mut=0;new MutationObserver((l)=>{window.__mut+=l.length}).observe(document,{subtree:true,childList:true,attributes:true,characterData:true});0');
    if (name.startsWith('Larghezza')) { await p.js('window.__el[' + i + '].focus()'); await p.key('ArrowRight'); } else await p.click('(window.__el[' + i + '])', { wait: 180 });
    const r = await p.js('({mut:window.__mut||window.__on!==window.__el[' + i + '].checked,calls:window.__calls?.slice(window.__c0).map(c=>c[0])??[],x:0})').catch(() => ({ mut: 1, calls: [] })); // la pagina si è ricaricata
    if (!r.mut && !r.calls.some((c) => !NOISE.includes(c))) no(view + ': «' + name + '» non fa niente');
    if (p.errors.length) no(view + ': «' + name + '» dà errore', p.errors[0].slice(0, 200));
    await p.close();
  } catch (e) { no(view + ': «' + name + '»', e.message.slice(0, 160)); }
} };
await Promise.all(Array.from({ length: 9 }, work));
await b.close();
console.log(total + ' pulsanti premuti in ' + Object.keys(VIEWS).length + ' viste; ' + (bad ? bad + ' problemi' : 'tutto ok'));
process.exit(bad ? 1 : 0);
