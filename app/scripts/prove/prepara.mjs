// «Prepara questo PC» e «Modelli gratuiti» con il backend finto: scelta, dipendenze, installazione, errori, guida. Salva gli screenshot.
// Uso: con `npx vite --port 1420` acceso, node scripts/prove/prepara.mjs
import { browser, sleep } from './cdp.mjs';
const b = await browser();
let bad = 0;
const ok = (n, v) => { if (!v) bad++; console.log(`${v ? 'ok  ' : 'NO  '} ${n}`); };
const text = (s) => `(document.querySelector(${JSON.stringify(s)})?.textContent ?? '')`;
const btn = (t) => `([...document.querySelectorAll('.main button')].find((x)=>x.textContent.trim().startsWith(${JSON.stringify(t)})))`;
const wait = async (p, e, ms = 9000) => { for (const t = Date.now(); Date.now() - t < ms; await sleep(60)) if (await p.js(e)) return true; return false; };
const open = (o) => b.page({ ...o, v: { ui: { prepare: 'open' }, ...o?.v } });
try {
  let p = await open();
  ok('la pagina si apre da sola la prima volta', await wait(p, `!!document.querySelector('.comp')`));
  ok('nove accesi, due ci sono già: ne restano sette', /^Installa 7 comp/.test(await p.js(text('.prep-b .primary'))));
  await p.shot('prepara-scelta');
  await p.click('#comp-node');
  ok('spento Node.js, si spegne anche la CLI di OpenPencil', await p.js(`!document.querySelector('#comp-openpencil-cli').checked`));
  await p.click('#comp-skillspector');
  ok('acceso SkillSpector, si accende anche uv', await p.js(`document.querySelector('#comp-uv').checked && document.querySelector('#comp-git').checked`));
  await p.click('#comp-node'); await p.click('#comp-openpencil-cli');
  await p.click(btn('Installa'));
  ok('durante il lavoro le caselle sono ferme', await p.js(`[...document.querySelectorAll('.comp input')].every((x)=>x.disabled)`));
  ok('finisce tutto', await wait(p, `/Aggiungi le chiavi/.test(${text('.prep-b')})`));
  await p.shot('prepara-fatto');
  await p.click(btn('Aggiungi le chiavi'));
  ok('porta alla guida dei modelli', await wait(p, `!!document.querySelector('.forn')`));
  await p.shot('modelli');
  ok('è aperto il primo fornitore senza chiave', (await p.js(text('.forn[open] summary b'))) === 'Groq');
  for (const [name, o] of Object.entries({
    'prepara-meta': { v: { prep: 'meta' } }, 'prepara-chiaro': { dark: false, v: { prep: 'meta', nowinget: true } }, 'prepara-stretta': { w: 900, h: 600, v: { prep: 'fresco' } }, 'prepara-zoom': { w: 900, h: 600, scale: 2, v: { prep: 'meta' } },
  })) { p = await open(o); await wait(p, `!!document.querySelector('.comp')`); await p.shot(name); ok(`${name}: niente esce di lato`, await p.js(`(()=>{const m=document.querySelector('.main');return m.scrollWidth<=m.clientWidth})()`)); }
  p = await open({ v: { prepko: 'node', passo: 150 } });
  await wait(p, `!!document.querySelector('.comp')`);
  await p.click(btn('Installa'));
  ok('un errore resta scritto e si può riprovare', await wait(p, `!!document.querySelector('.comp.error button') && !document.querySelector('.comp.now')`));
  p = await open({ v: { passo: 500 } });
  await wait(p, `!!document.querySelector('.comp')`);
  await p.click(btn('Installa')); await p.click(btn('Ferma'));
  ok('si ferma dopo quello in corso', await wait(p, `!document.querySelector('.comp.now')`) && await p.js(`document.querySelectorAll('.comp.missing').length > 4`));
  p = await b.page({});
  ok('chi ha aggiornato non la vede', await p.js(`!document.querySelector('.prep')`));
  for (const [name, o] of Object.entries({ 'modelli-chiaro': { dark: false, v: { keys: { google: 'healthy' } } }, 'modelli-niente': { v: { nollm: true, miss: ['Node.js 22.13 o più recente'] } }, 'modelli-stretta': { w: 900, h: 700 } })) {
    p = await b.page(o); await p.click(`[...document.querySelectorAll('button')].find((x)=>x.textContent==='Guida')`.replace(/^/, '(') + ')'); await p.click(`([...document.querySelectorAll('[role=tab]')].find((x)=>x.textContent==='Modelli gratuiti'))`);
    await wait(p, `!!document.querySelector('.forn')`); await p.shot(name);
    ok(`${name}: niente esce di lato`, await p.js(`(()=>{const m=document.querySelector('.main');return m.scrollWidth<=m.clientWidth})()`));
  }
} catch (e) { bad++; console.log('NO  ' + e.stack); } finally { await b.close?.(); }
process.exit(bad ? 1 : 0);
