// Pilota minimo per Chrome o Edge senza finestra: apre la pagina con il backend finto (mock.js), esegue passi, salva screenshot.
// Prima va avviata la pagina: `npx vite --port 1420` in app/. Gli screenshot finiscono in <Temp>/launcher-prove.
// Le prove girano a movimento ridotto; con MOTO=1 davanti, con tutte le animazioni.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
const HERE = dirname(fileURLToPath(import.meta.url));
const MOCK = readFileSync(join(HERE, 'mock.js'), 'utf8');
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe', 'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe'];
const OUT = join(tmpdir(), 'launcher-prove');
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export async function browser() {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-prove-'));
  const p = spawn(EDGE.find((x) => existsSync(x)), ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`, '--no-first-run', '--enable-features=msOverlayScrollbarWinStyle,msOverlayScrollbarWinStyleAnimation,OverlayScrollbar,FluentOverlayScrollbar,FluentScrollbar', '--force-device-scale-factor=1', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  process.once('exit', () => p.kill()); // anche se la prova si interrompe a metà, il browser nascosto non resta acceso
  const ws = await new Promise((ok, ko) => { let b = ''; p.stderr.on('data', (d) => { b += d; const m = /DevTools listening on (ws:\S+)/.exec(b); if (m) ok(m[1]); }); setTimeout(() => ko(new Error('il browser non parte')), 60000); });
  const s = new WebSocket(ws); await new Promise((r) => { s.onopen = r; });
  let n = 0; const wait = new Map(), ev = [];
  s.onmessage = (m) => { const o = JSON.parse(m.data); if (o.id) { const w = wait.get(o.id); wait.delete(o.id); o.error ? w[1](new Error(o.error.message)) : w[0](o.result); } else ev.forEach((f) => f(o)); };
  const send = (method, params = {}, sessionId) => new Promise((ok, ko) => { const id = ++n; wait.set(id, [ok, ko]); s.send(JSON.stringify({ id, method, params, sessionId })); });
  return {
    async page({ url = `http://localhost:${process.env.PORTA ?? 1420}/`, v = {}, w = 1360, h = 840, scale = 1, dark = true, reduced = !process.env.MOTO, forced = false, ready = '!!window.__ready', font = '', settle = reduced ? 250 : 1900 } = {}) {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
      const c = (m, q) => send(m, q, sessionId);
      const errors = [];
      ev.push((o) => { if (o.sessionId !== sessionId) return; if (o.method === 'Runtime.exceptionThrown') errors.push(o.params.exceptionDetails.exception?.description ?? o.params.exceptionDetails.text); if (o.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(o.params.type)) errors.push(o.params.args.map((a) => a.value ?? a.description).join(' ').slice(0, 300)); });
      await c('Page.enable'); await c('Runtime.enable');
      await c('Emulation.setDeviceMetricsOverride', { width: Math.round(w / scale), height: Math.round(h / scale), deviceScaleFactor: scale, mobile: false });
      await c('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }, { name: 'prefers-reduced-motion', value: reduced ? 'reduce' : 'no-preference' }, { name: 'forced-colors', value: forced ? 'active' : 'none' }] });
      await c('Emulation.setFocusEmulationEnabled', { enabled: true });
      await c('Page.addScriptToEvaluateOnNewDocument', { source: `window.__V=${JSON.stringify(v)};${MOCK}` });
      await c('Page.navigate', { url });
      const js = async (e) => { const r = await c('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true, userGesture: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result.value; };
      for (let i = 0; i < 400; i++) { if (await js(ready).catch(() => false)) break; await sleep(100); }
      if (font === 'archivo') await js(`document.documentElement.classList.remove('netto')`);
      await sleep(settle); // con le animazioni: dopo la scena d'apertura
      const at = async (sel) => js(`(()=>{const e=${sel.startsWith('(') ? sel : `document.querySelector(${JSON.stringify(sel)})`};if(!e)return null;e.scrollIntoView({block:'nearest'});const r=e.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
      const mouse = (type, p, o = {}) => c('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: o.button ?? 'left', clickCount: o.n ?? 1, ...(type === 'mouseMoved' ? { button: 'none' } : {}) });
      const api = {
        js, errors, c, on: (method, f) => ev.push((o) => { if (o.sessionId === sessionId && o.method === method) f(o.params); }),
        async shot(name) { const { data } = await c('Page.captureScreenshot', { format: 'png' }); mkdirSync(OUT, { recursive: true }); writeFileSync(join(OUT, name + '.png'), Buffer.from(data, 'base64')); },
        async hover(sel) { const p = await at(sel); if (!p) throw new Error('non trovato: ' + sel); await mouse('mouseMoved', p); await sleep(60); },
        async click(sel, o = {}) { const p = await at(sel); if (!p) throw new Error('non trovato: ' + sel); await mouse('mouseMoved', p); for (let i = 1; i <= (o.times ?? 1); i++) { await mouse('mousePressed', p, { ...o, n: i }); await mouse('mouseReleased', p, { ...o, n: i }); } await sleep(o.wait ?? 120); },
        async key(key, o = {}) { const code = { Enter: 13, Escape: 27, Tab: 9, ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, Home: 36, End: 35, F10: 121, ' ': 32 }[key] ?? key.toUpperCase().charCodeAt(0); const m = (o.ctrl ? 2 : 0) | (o.shift ? 8 : 0) | (o.alt ? 1 : 0); const text = key === 'Enter' ? '\r' : key.length === 1 && !o.ctrl ? key : undefined; const q = { key, code: key.length === 1 ? 'Key' + key.toUpperCase() : key, windowsVirtualKeyCode: code, modifiers: m }; await c('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', ...q, text }); await c('Input.dispatchKeyEvent', { type: 'keyUp', ...q }); await sleep(o.wait ?? 60); },
        async type(t) { await c('Input.insertText', { text: t }); await sleep(80); },
        close: () => send('Target.closeTarget', { targetId }),
      };
      return api;
    },
    async close() { await send('Browser.close').catch(() => {}); s.close(); await sleep(500); try { rmSync(dir, { recursive: true, force: true }); } catch {} },
  };
}
