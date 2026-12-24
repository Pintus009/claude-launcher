// Contrasti misurati sulla pagina disegnata: ogni testo sul suo fondo (4,5), linee, barre e fermate (3), nei due temi e con le 9 linee,
// a riposo e con il mouse sopra. Uso, con "npx vite --port 1420" acceso: node scripts/prove/colori.mjs
import { browser, sleep } from './cdp.mjs';
const LINES = ['rosso', 'verde', 'giallo', 'blu', 'lilla', 'petrolio', 'magenta', 'bruno', 'ardesia'];
const b = await browser(); let n = 0; const bad = new Map();
const LIB = `(()=>{
  const g=Object.assign(document.createElement('canvas'),{width:1,height:1}).getContext('2d',{willReadFrequently:true}),memo={};
  const px=(c)=>memo[c]??=(()=>{g.clearRect(0,0,1,1);g.fillStyle=c;g.fillRect(0,0,1,1);const d=g.getImageData(0,0,1,1).data;return [d[0],d[1],d[2],d[3]/255]})();
  const over=(a,b)=>[0,1,2].map(i=>a[i]*a[3]+b[i]*(1-a[3])).concat(1);
  // il fondo della voce scelta è un elemento a parte (.pill) che le scorre dietro
  const pill=(x)=>x.matches('.seg label:has(:checked)')?x.parentElement.querySelector('.pill'):x.matches('.proj.sel')?x.closest('.projs-w').querySelector('.pill'):x.matches('.side-foot .btn[aria-current]')?x.parentElement.querySelector('.pill'):null;
  const bg=(e)=>{const l=[];for(let x=e;x;x=x.parentElement){let c=px(getComputedStyle(x).backgroundColor);const q=!c[3]&&pill(x);if(q)c=px(getComputedStyle(q).backgroundColor);if(x.matches('.stop')&&!l.length){const a=px(getComputedStyle(x,'::after').backgroundColor);if(a[3])c=a}if(c[3])l.push(c);if(c[3]===1)break;if(x.matches('dialog,[popover]')&&c[3]===1)break}let r=px(getComputedStyle(document.body).backgroundColor);for(const c of l.reverse())r=over(c,r);return r};
  const lum=(c)=>{const [r,g,b]=c.map(v=>{v/=255;return v<=.04045?v/12.92:((v+.055)/1.055)**2.4});return .2126*r+.7152*g+.0722*b};
  const ratio=(a,b)=>{const [x,y]=[lum(a.slice(0,3)),lum(b.slice(0,3))].sort((p,q)=>q-p);return (x+.05)/(y+.05)};
  const name=(e)=>e.tagName.toLowerCase()+(typeof e.className==='string'&&e.className?'.'+e.className.trim().split(/\\s+/).join('.'):'')+' «'+e.textContent.trim().slice(0,24)+'»';
  const seen=(e)=>{if(!e.getClientRects().length||e.closest('.sr-only'))return false;for(let x=e;x;x=x.parentElement){const s=getComputedStyle(x);if(s.visibility==='hidden'||+s.opacity<.05)return false}return true};
  window.__scan=(root)=>{const out=[];let k=0;
    const box=root||document.querySelector('dialog[open]')||document.body;
    for(const e of [box,...box.querySelectorAll('*')]){if(!(e instanceof HTMLElement)||e.matches('option')||!seen(e))continue;
      if([...e.childNodes].some(t=>t.nodeType===3&&t.data.trim())){const f=bg(e),c=over(px(getComputedStyle(e).color),f),r=ratio(c,f);k++;if(r<4.5)out.push([name(e),r])}
      const s=getComputedStyle(e),page=()=>bg(e.parentElement);
      if(e.matches('.cat-bar i,.lim-bar i')&&e.offsetWidth){const r=ratio(px(s.backgroundColor),e.matches('.lim-bar i')?bg(e.parentElement):page());k++;if(r<3)out.push([name(e)+' barra',r])}
      if(e.matches('.stop-i,.stops label>i')){const r=ratio(px(s.borderTopColor),px(getComputedStyle(document.body).backgroundColor));k++;if(r<3)out.push([name(e)+' fermata',r])}
      if(e.matches('.stop:not(:only-child),.stops-f,.stops-t,.tabs .pill')){const r=ratio(px(e.matches('.stop')?getComputedStyle(e,'::before').backgroundColor:e.matches('.stops-t')?s.borderTopColor:s.backgroundColor),px(getComputedStyle(document.body).backgroundColor));k++;if(r<3)out.push([name(e)+' linea',r])}
      if(e.matches('.menu-sw button')){const r=ratio(px(s.borderTopColor),bg(e.parentElement));k++;if(r<3)out.push([name(e)+' campione',r])}
    }return [k,out]};0})()`;
const btn = (t, where = '') => '([...document.querySelectorAll("' + where + ' button")].find(e=>e.offsetParent&&e.textContent.trim().startsWith(' + JSON.stringify(t) + ')))';
const jobs = [];
for (const dark of [true, false]) {
  const tema = dark ? 'scuro' : 'chiaro';
  const scan = async (p, where, root = '') => { const [k, l] = await p.js('window.__scan(' + root + ')'); n += k; for (const [e, r] of l) bad.set(tema + ', ' + where.replace(/ \(.*/, '') + ': ' + e, [r, where]); };
  // il mouse su un esemplare di ogni tipo di comando; si misura solo la zona attorno
  const hovers = async (p, where) => {
    const pts = await p.js('(()=>{const s=new Set();window.__h=[];for(const e of (document.querySelector("dialog[open]")||document.querySelector(".menu:popover-open")||document).querySelectorAll("button,summary,.stop,.cmd,.seg label,.switch,.stops label,select")){if(!e.getClientRects().length)continue;const r=e.getBoundingClientRect();if(r.bottom>innerHeight||r.top<0)continue;const k=e.className+"|"+e.tagName+"|"+(e.closest("[class]:not(button)")?.className??"")+"|"+(e.getAttribute("aria-selected")||e.getAttribute("aria-pressed")||e.getAttribute("aria-disabled")||e.querySelector?.("input")?.checked||"");if(s.has(k))continue;s.add(k);window.__h.push(e)}return window.__h.length})()');
    for (let i = 0; i < pts; i++) { await p.hover('(window.__h[' + i + '])').catch(() => {}); await scan(p, where + ' (mouse sopra)', 'window.__h[' + i + '].closest("li,fieldset")||window.__h[' + i + ']'); }
  };
  for (const line of LINES) jobs.push(async () => {
    const p = await b.page({ dark, h: 1000, v: { line, lim: 'hot' } }); await p.js(LIB);
    await scan(p, line + ', sessioni'); await hovers(p, line + ', sessioni');
    await p.click('[data-tab="startup"]'); await p.js('document.querySelectorAll(".cat-h[aria-expanded=false]").forEach(e=>e.click())'); await sleep(60); await scan(p, line + ', all\'avvio'); await p.hover('.cat-h'); await scan(p, line + ', all\'avvio (mouse sopra)');
    if (['giallo', 'lilla'].includes(line)) await p.shot('colori-' + tema + '-' + line + '-avvio');
    await p.click('[data-tab="sessions"]'); if (['giallo', 'lilla'].includes(line)) await p.shot('colori-' + tema + '-' + line);
    await p.click('.proj:nth-child(4) .proj-btn', { button: 'right' }); await scan(p, line + ', menu', 'document.querySelector(".menu")'); await hovers(p, line + ', menu'); if (line === 'lilla') await p.shot('colori-' + tema + '-menu');
    await p.close();
  });
  for (const [where, v, prep] of [
    ['impostazioni', { accounts: true, hidden: true, modes: [{ kind: 'model', value: 'fable', why: 'Prova' }] }, async (p) => { await p.click(btn('Impostazioni')); await p.click('.set-hidden summary', { wait: 200 }); }],
    ['guida', {}, async (p) => { await p.click(btn('Guida')); }],
    ['guida, comandi', {}, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="cmds"]', { wait: 300 }); }],
    ['guida, modelli gratuiti', {}, async (p) => { await p.click(btn('Guida')); await p.click('[data-tab="models"]', { wait: 300 }); }],
    ['prepara questo PC', { ui: { prepare: 'open' }, nowinget: true }, async () => { await sleep(300); }],
    ['prepara, al lavoro', { ui: { prepare: 'open' }, prep: 'meta' }, async () => { await sleep(300); }],
    ['nuovo progetto', {}, async (p) => { await p.click(btn('Nuovo progetto'), { wait: 350 }); }],
    ['avviso di errore', { launcherr: true }, async (p) => { await p.click('.go-new', { wait: 300 }); }],
    ['installazione in corso', { noclaude: true }, async (p) => { await p.js('window.__TAURI_INTERNALS__.invoke=((f)=>(c,a)=>c==="install_claude"?new Promise(()=>{}):f(c,a))(window.__TAURI_INTERNALS__.invoke);0'); await p.click('.notice .btn'); }],
    ['nessun progetto', { empty: true }, async () => {}],
  ]) jobs.push(async () => { const p = await b.page({ dark, h: 1400, v }); await p.js(LIB); await prep(p); await scan(p, where); await hovers(p, where); if (where === 'impostazioni') await p.shot('colori-' + tema + '-impostazioni'); await p.close(); });
}
const errs = [];
await Promise.all(Array.from({ length: 6 }, async () => { while (jobs.length) { try { await jobs.shift()(); } catch (e) { errs.push(e.message.slice(0, 200)); } } }));
await b.close();
for (const e of errs) console.log('ERRORE', e);
for (const [k, [r, w]] of [...bad].slice(0, 40)) console.log('NO ', k, r.toFixed(2), w);
console.log(n + ' misure; ' + (bad.size || errs.length ? bad.size + ' sotto soglia, ' + errs.length + ' errori' : 'tutte a norma'));
process.exit(bad.size || errs.length ? 1 : 0);
