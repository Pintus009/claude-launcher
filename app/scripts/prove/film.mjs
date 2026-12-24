// Fotogrammi dell'app vera durante un'animazione, in un'immagine sola: animazioni e attese della pagina vanno a rallentatore.
//   node scripts/prove/film.mjs <uscita.png> <scena>        con `npx vite --port 1420` acceso; scene in fondo. Serve ffmpeg.
import { writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { browser, sleep } from './cdp.mjs';
const [out, name] = process.argv.slice(2);
const T = (t) => `([...document.querySelectorAll('button')].find(e=>e.textContent.trim().startsWith(${JSON.stringify(t)})))`;
const proj = (t) => `([...document.querySelectorAll('.proj-btn')].find(e=>e.textContent.includes(${JSON.stringify(t)})))`;
/** prima: preparazione; via: ciò che fa partire la scena; ms: istanti; clip: x, y, larghezza, altezza; col: colonne. */
const SCENE = {
  apertura: { hold: true, ms: [0, 120, 240, 380, 560, 800, 1100], clip: [0, 0, 1360, 840], col: 2, scale: 0.6 },
  progetto: { via: [proj('Fatture')], ms: [40, 110, 180, 260, 360, 500, 700, 950], clip: [0, 0, 1360, 840], col: 2, scale: 0.6 },
  impostazioni: { via: [T('Impostazioni')], ms: [40, 120, 220, 340, 500, 800], clip: [0, 0, 1360, 840], col: 2, scale: 0.6 },
  modello: { via: [`(document.querySelector('.seg input[value=haiku]'))`], ms: [30, 80, 130, 200, 320, 450], clip: [270, 165, 640, 100], col: 2 },
  sforzo: { via: [`(document.querySelector('.stops input'))`], ms: [30, 90, 150, 220, 300, 420], clip: [270, 165, 640, 100], col: 2 },
  interruttore: { via: [`(document.querySelector('.launch .switch input'))`], ms: [20, 60, 100, 160, 240, 400], clip: [860, 165, 260, 70], col: 3 },
  scheda: { via: [T("All'avvio")], ms: [30, 80, 140, 220, 320, 500], clip: [270, 280, 750, 400], col: 3, scale: 0.8 },
  categoria: { prima: [T("All'avvio")], via: [T('Plugin')], ms: [30, 80, 140, 220, 320, 500], clip: [270, 280, 750, 560], col: 3, scale: 0.8 },
  chiudi: { prima: [T("All'avvio"), T('Plugin')], via: [T('Plugin')], ms: [30, 80, 140, 200, 260], clip: [270, 280, 750, 560], col: 3, scale: 0.8 },
  spegni: { prima: [T("All'avvio")], via: [`(document.querySelector('.ld .switch input'))`], ms: [40, 120, 200, 320, 500], clip: [270, 280, 750, 220], col: 2 },
  altre: { via: [T('Mostra altre')], ms: [40, 100, 160, 240, 340, 600], clip: [270, 600, 750, 240], col: 2 },
  archiviate: { via: [T('Mostra archiviate')], ms: [40, 100, 160, 240, 340, 600], clip: [270, 330, 750, 510], col: 3, scale: 0.8 },
  menu: { via: [{ sel: proj('Meteo'), button: 'right' }], ms: [20, 60, 100, 160, 260, 450], clip: [0, 380, 420, 330], col: 3 },
  menuvia: { prima: [{ sel: proj('Meteo'), button: 'right' }], via: [{ sel: '.band' }], ms: [20, 50, 80, 120, 200], clip: [0, 380, 420, 330], col: 3 },
  fissa: { prima: [{ sel: proj('Meteo'), button: 'right' }], via: [T('Fissa in alto')], ms: [40, 110, 180, 260, 360, 600], clip: [0, 270, 260, 280], col: 3 },
  finestra: { via: [T('Nuovo progetto')], ms: [30, 100, 180, 260, 340, 460], clip: [380, 220, 600, 400], col: 3, scale: 0.8 },
  finestravia: { prima: [T('Nuovo progetto')], via: [T('Annulla')], ms: [20, 60, 100, 150, 230], clip: [380, 220, 600, 400], col: 3, scale: 0.8 },
  avvia: { v: { live: false }, via: ['.go-new'], ms: [40, 120, 200, 300, 400, 520, 700, 900], clip: [270, 60, 800, 110], col: 2 },
  avviso: { v: { live: false }, via: ['.go-new'], ms: [60, 140, 240, 360, 520, 2000, 3560, 3680], clip: [860, 740, 500, 100], col: 2 },
  riprendi: { via: [`(document.querySelectorAll('.stop .btn')[3])`], ms: [40, 120, 220, 340, 500], clip: [270, 430, 750, 120], col: 2 },
  attesa: { v: { lento: true }, ms: [350, 600, 850, 1100, 1350, 1600], clip: [270, 330, 400, 60], col: 3 },
  vive: { ms: [100, 500, 900, 1300, 1700, 2100, 2500, 2900], clip: [0, 100, 330, 280], col: 4 },
};
const s = SCENE[name];
if (!s) { console.log(Object.keys(SCENE).join(' ')); process.exit(1); }
const b = await browser();
const p = await b.page({ v: { ...s.v, ferma: !!s.hold }, dark: !process.argv.includes('chiaro'), reduced: false, ...(s.hold && { settle: 0 }), font: 'archivo', ready: s.hold ? '!!window.__ferma' : '!!window.__ready' });
for (const x of s.prima ?? []) { await p.click(typeof x === 'string' ? x : x.sel, x); await sleep(900); }
const frames = mkdtempSync(join(tmpdir(), 'film-'));
const SLOW = 12;
await p.c('Animation.enable');
const slow = async () => { await p.c('Animation.setPlaybackRate', { playbackRate: 1 / SLOW }); await p.js(`(()=>{const t=window.setTimeout;window.setTimeout=(f,ms,...a)=>t(f,(ms||0)*${SLOW},...a)})()`); };
for (const x of s.via ?? []) { const sel = typeof x === 'string' ? x : x.sel; await p.hover(sel); await sleep(300); await slow(); await p.click(sel, { ...x, wait: 0 }); }
if (s.hold) { await slow(); await p.js('void window.__vai()'); }
if (!s.via && !s.hold) await slow();
const t0 = performance.now(); let i = 0;
const [x, y, width, height] = s.clip;
for (const ms of s.ms) {
  await sleep(Math.max(0, ms * SLOW - (performance.now() - t0) - 30));
  const { data } = await p.c('Page.captureScreenshot', { format: 'png', clip: { x, y, width, height, scale: s.scale ?? 1 } });
  writeFileSync(join(frames, `${String(i++).padStart(2, '0')}.png`), Buffer.from(data, 'base64'));
}
execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-i', join(frames, '%02d.png'), '-vf', `tile=${s.col}x${Math.ceil(i / s.col)}:padding=6:color=red`, '-frames:v', '1', out]);
rmSync(frames, { recursive: true, force: true });
if (p.errors.length) console.log('ERRORI', p.errors);
await b.close(); process.exit(0);
