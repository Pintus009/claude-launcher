// Giro con la sola tastiera e controlli di comportamento. Uso, con `npx vite --port 1420` acceso: node scripts/prove/tastiera.mjs
import { browser, sleep } from './cdp.mjs';
const b = await browser(); let bad = 0;
const ok = (n, v, x) => { if (!v) bad++; console.log(v ? 'ok ' : 'NO ', n, v ? '' : JSON.stringify(x ?? '')); };
const act = (p) => p.js(`(()=>{const e=document.activeElement;if(e===document.body)return 'BODY';return (e.getAttribute('aria-label')||e.labels?.[0]?.textContent||e.textContent||e.tagName).trim().replace(/\\s+/g,' ').slice(0,60)})()`);
const vis = (p) => p.js(`(()=>{const e=document.activeElement;const c=[e,e.nextElementSibling,e.parentElement].filter(Boolean).some(x=>getComputedStyle(x).outlineStyle!=='none'&&parseFloat(getComputedStyle(x).outlineWidth)>=2||x.className==='side-grip'||getComputedStyle(x,'::after').backgroundColor!=='rgba(0, 0, 0, 0)'&&x.className==='side-grip');return c})()`);
await Promise.all([
  (async () => { // ordine e visibilità del fuoco
    const p = await b.page(); const seq = [], hidden = [];
    for (let i = 0; i < 70; i++) { await p.key('Tab', { wait: 15 }); const a = await act(p); if (a.startsWith('Cerca progetti') && i > 5) break; if (await p.js('document.activeElement===document.body')) break; seq.push(a); if (!(await vis(p))) hidden.push(a); }
    ok('fuoco sempre visibile', !hidden.length, hidden);
    ok('poche fermate di Tab', seq.length <= 45, seq); ok('Tab arriva a tutto', ['Nuova sessione', 'Vai alla finestra', 'Sessioni', 'Filtra le sessioni', 'Impostazioni', 'Permessi'].every((t) => seq.some((s) => s.startsWith(t))), seq);
    console.log('    fermate di Tab:', seq.length);
    await p.close();
  })(),
  (async () => { // progetti, menu, colore
    const p = await b.page();
    await p.key('f', { ctrl: true }); ok('Ctrl+F va alla ricerca', (await act(p)) === 'Cerca progetti', await act(p));
    await p.key('ArrowDown'); await p.key('ArrowDown'); ok('frecce tra i progetti', (await act(p)).startsWith('RIricettario'), await act(p));
    await p.key('ArrowUp'); await p.key('ArrowUp'); ok('su dal primo torna alla ricerca', (await act(p)) === 'Cerca progetti', await act(p));
    await p.type('mete'); await p.key('Enter', { wait: 200 }); ok('Invio apre il primo trovato', (await p.js(`document.querySelector('h1').textContent`)) === 'Meteo');
    ok('barra del titolo ridipinta', (await p.js('window.__caption.color')) === (await p.js(`getComputedStyle(document.querySelector('.app')).getPropertyValue('--fascia').trim()`)), await p.js('window.__caption'));
    await p.js(`document.querySelector('.proj.sel .proj-btn').focus()`);
    await p.js(`document.activeElement.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))`); await sleep(120);
    ok('menu da tastiera, fuoco sulla prima voce', (await act(p)) === 'Fissa in alto', await act(p));
    for (let i = 0; i < 5; i++) await p.key('ArrowDown'); ok('frecce fino ai colori', (await act(p)) === 'Verde' || (await act(p)) === 'Rosso' || (await act(p)) === 'Giallo', await act(p));
    await p.key('ArrowRight'); const c = await act(p); await p.key('Enter', { wait: 200 });
    ok(`colore cambiato (${c})`, (await p.js(`window.__db.projects.find(p=>p.name==='Meteo').line`)) === c.toLowerCase(), await p.js(`window.__db.projects.find(p=>p.name==='Meteo').line`));
    ok('il menu si chiude e il fuoco torna alla riga', !(await p.js(`!!document.querySelector('.menu:popover-open')`)) && (await act(p)).includes('Meteo'), await act(p));
    await p.close();
  })(),
  (async () => { // opzioni, schede, sessioni
    const p = await b.page();
    await p.js(`document.querySelector('.seg input:checked').focus()`); await p.key('ArrowRight', { wait: 150 });
    ok('freccia cambia modello e spegne Fast', JSON.stringify(await p.js(`(({model,speed})=>[model,speed])(window.__db.projects[1].launch)`)) === '["sonnet","standard"]', await p.js('window.__db.projects[1].launch'));
    ok('il suggerimento segue', (await p.js(`document.querySelector('.hint').textContent`)).startsWith('Sonnet'));
    await p.js(`document.querySelector('.stops input:checked').focus()`); await p.key('ArrowRight', { wait: 150 }); ok('freccia cambia sforzo', (await p.js('window.__db.projects[1].launch.effort')) === 'max');
    await p.js(`document.querySelector('[role=tab][aria-selected=true]').focus()`); await p.key('ArrowRight', { wait: 150 }); ok('freccia cambia scheda', (await act(p)).startsWith("All'avvio"), await act(p));
    await p.key('Home', { wait: 150 }); await p.js(`document.querySelectorAll('.stop .btn')[1].focus()`); await p.key('ArrowDown'); await p.key('Enter', { wait: 200 });
    ok('Invio sulla riga: sessione lunga chiede', (await p.js(`document.querySelector('dialog[open] h2')?.textContent`)) === 'Sessione lunga');
    await p.key('Escape', { wait: 150 }); ok('Esc e fuoco di nuovo sulla riga', (await act(p)).startsWith('Riprendi Controllo completo'), await act(p));
    await p.close();
  })(),
  (async () => { // sessioni aperte, copia
    const p = await b.page();
    await p.click('.stop.live .stop-t', { button: 'right' }); await p.click(`([...document.querySelectorAll('.menu button')].find(e=>e.textContent==='Apri una copia'))`, { wait: 250 });
    const l = await p.js('window.__launches?.[0]'); ok('copia: sessione di partenza, fork e id nuovo', l && l.fork && l.session.startsWith('00000001') && l.newId && l.newId !== l.session, l);
    await p.click('.stop.live .btn'); ok('Vai porta alla finestra', (await p.js(`window.__calls.filter(c=>c[0]==='focus_session').length`)) === 1);
    await p.click('.live-btn.waiting', { wait: 200 }); ok('clic su una sessione aperta altrove: va al progetto e lo dice', (await p.js(`document.querySelector('h1').textContent`)) === 'Catalogo libri' && (await p.js(`[...document.querySelectorAll('.toast')].pop()?.textContent`))?.includes('Non è stata avviata da qui'), await p.js(`[document.querySelector('h1').textContent,...[...document.querySelectorAll('.toast')].map(t=>t.textContent)]`));
    ok('aperte: prima chi aspetta', (await p.js(`document.querySelector('.live-btn').className`)).includes('waiting'));
    await p.close();
  })(),
  (async () => { // niente si sposta quando si cambia opzione
    for (const [w, h] of [[1360, 840], [900, 600]]) {
      const p = await b.page({ w, h, v: { live: false } });
      const pos = () => p.js(`JSON.stringify([...document.querySelectorAll('.pick,.hint,.tabs,.stop')].map(e=>{const r=e.getBoundingClientRect();return [Math.round(r.x),Math.round(r.y)]}))`);
      const base = await pos(); const moved = [];
      const n = await p.js(`document.querySelectorAll('.launch label:has(input:not(:disabled))').length`);
      for (let i = 0; i < n; i++) { const t = await p.js(`(()=>{const l=[...document.querySelectorAll('.launch label:has(input)')][${i}];const r=l.getBoundingClientRect();return [l.textContent||'Ultracode',r.x+r.width/2,r.y+r.height/2]})()`); await p.c('Input.dispatchMouseEvent', { type: 'mouseMoved', x: t[1], y: t[2] }); await sleep(20); if ((await pos()) !== base) moved.push('sopra ' + t[0]); for (const type of ['mousePressed', 'mouseReleased']) await p.c('Input.dispatchMouseEvent', { type, x: t[1], y: t[2], button: 'left', clickCount: 1 }); await sleep(60); if ((await pos()) !== base) moved.push(t[0]); }
      ok(`nulla si sposta cambiando opzione, ${w}×${h}`, !moved.length, moved); 
      const over = await p.js(`[...document.querySelectorAll('.main *')].filter(e=>e.scrollWidth>e.clientWidth+9&&getComputedStyle(e).overflowX==='visible'&&e.clientWidth>0&&!e.closest('.sr-only')).map(e=>e.className).slice(0,5)`); ok(`niente esce dai bordi, ${w}×${h}`, !over.length, over);
      if (w === 900) ok('a 900×600 si vedono almeno 3 sessioni', (await p.js(`[...document.querySelectorAll('.stop')].filter(e=>e.getBoundingClientRect().bottom<=600).length`)) >= 3);
      await p.close();
    }
  })(),
]);
await b.close(); console.log(bad ? `${bad} problemi` : 'tutto ok');
