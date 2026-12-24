// «Prepara questo PC» con l'exe vero, senza finestra: winget finto, cartelle finte, download veri (icone Phosphor, skill). Non tocca questo PC.
// Uso, dopo node scripts/pacchetto.mjs: node scripts/prove/prepara-vero.mjs [exe installato]
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const exe = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'src-tauri', 'target', 'release', 'claude-launcher.exe');
const T = mkdtempSync(join(tmpdir(), 'prep vero-')), d = (n) => { const p = join(T, n); mkdirSync(p, { recursive: true }); return p; }; // con uno spazio nel percorso, come certi nomi utente
// Windows cerca le sue cartelle sotto USERPROFILE: se mancano WebView2 non parte
const env = { ...process.env, CLAUDE_LAUNCHER_HOME: d('dati'), CLAUDE_CONFIG_DIR: d('claude'), USERPROFILE: d('utente'), LOCALAPPDATA: d('utente/AppData/Local'), APPDATA: d('utente/AppData/Roaming'), ProgramFiles: d('pf'), CLAUDE_LAUNCHER_HIDDEN: '1', CLAUDE_LAUNCHER_TOAST_LOG: join(T, 'avvisi.txt'), CLAUDE_LAUNCHER_WINGET: join(T, 'winget.cmd'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9377', WEBVIEW2_USER_DATA_FOLDER: d('webview') };
for (const k of Object.keys(env)) if (/^CLAUDE_CODE|^CLAUDECODE/.test(k)) delete env[k];
const mode = (m) => writeFileSync(join(T, 'modo.txt'), m);
writeFileSync(join(T, 'winget.cmd'), ['@echo off', 'if "%~1"=="--version" (echo v1.12.0& exit /b 0)', `echo %*>>"${join(T, 'winget.log')}"`, `set /p M=<"${join(T, 'modo.txt')}"`,
  'if "%M%"=="rete" exit /b -2147012889', 'if "%M%"=="permesso" exit /b -1978334964', 'if "%M%"=="riavvio" exit /b -1978334967', 'if "%M%"=="bugia" exit /b 0',
  'mkdir "%LOCALAPPDATA%\\Programs\\freellmapi-desktop" 2>nul', 'echo x>"%LOCALAPPDATA%\\Programs\\freellmapi-desktop\\FreeLLMAPI.exe"', 'exit /b 0'].join('\r\n'));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let bad = 0;
const ok = (n, v, more = '') => { if (!v) bad++; console.log(`${v ? 'ok  ' : 'NO  '} ${n}${v ? '' : ' ' + more}`); };
const p = spawn(exe, [], { env, stdio: 'ignore' });
try {
  let page;
  for (let i = 0; i < 80 && !page; i++) { await sleep(250); page = await fetch('http://127.0.0.1:9377/json').then((r) => r.json()).then((l) => l.find((t) => t.type === 'page' && !/aggiorno/.test(t.url)), () => null); }
  const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
  let id = 0; const cb = {}; ws.onmessage = (m) => { const j = JSON.parse(m.data); cb[j.id]?.(j); };
  const js = (e) => new Promise((r, no) => { cb[++id] = (j) => (j.result?.exceptionDetails ? no(new Error(j.result.exceptionDetails.exception?.description ?? j.result.exceptionDetails.exception?.value ?? 'errore')) : r(j.result.result.value)); ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: e, awaitPromise: true, returnByValue: true } })); });
  const call = (c, a = {}) => js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
  const run = async (ids, ms = 240000) => { let s = await call('prepara_start', { ids }); for (const t = Date.now(); s.running && Date.now() - t < ms; await sleep(250)) s = await call('prepara_state', { scan: false }); return Object.fromEntries(s.items.map((i) => [i.id, i])); };
  for (let i = 0; i < 60 && !(await js(`!!document.querySelector('.comp')`)); i++) await sleep(250);
  ok('al primo avvio si apre la preparazione', await js(`!!document.querySelector('.comp')`));
  const first = Object.fromEntries((await call('prepara_state', { scan: true })).items.map((i) => [i.id, i]));
  console.log('     ' + Object.values(first).map((i) => `${i.id}=${i.state === 'there' ? i.version || 'sì' : 'no'}`).join(' '));
  ok('i programmi veri si riconoscono', ['git', 'node', 'python', 'rtk', 'openpencil-cli', 'uv', 'gh', 'buildtools'].every((i) => first[i].state === 'there'));
  ok('quello che manca nelle cartelle finte manca', ['freellmapi', 'phosphor', 'config'].every((i) => first[i].state === 'missing'));
  for (const [m, re] of [['rete', /connessione/], ['permesso', /annullata/], ['bugia', /non risponde ancora/]]) { mode(m); const r = await run(['freellmapi']); ok(`winget: ${m}`, r.freellmapi.state === 'error' && re.test(r.freellmapi.error), JSON.stringify(r.freellmapi)); }
  mode('riavvio'); ok('winget: riavvio', (await run(['freellmapi'])).freellmapi.state === 'reboot');
  mode('rete'); const dep = await run(['config']); ok('chi dipende da un errore lo dice', dep.config.error === 'manca:freellmapi', JSON.stringify(dep.config));
  mode('ok'); writeFileSync(join(env.CLAUDE_CONFIG_DIR, 'CLAUDE.md'), 'mio'); writeFileSync(join(env.CLAUDE_CONFIG_DIR, 'settings.json'), '{"language":"english"}');
  const all = await run(['config', 'phosphor']);
  ok('riuscito dopo gli errori', all.freellmapi.state === 'there', JSON.stringify(all.freellmapi));
  ok('icone Phosphor scaricate', all.phosphor.state === 'there' && existsSync(join(env.USERPROFILE, '.local/share/phosphor-icons/SVGs Flat/regular/house.svg')), JSON.stringify(all.phosphor));
  ok('niente resti del download', readdirSync(join(env.USERPROFILE, '.local/share')).length === 1);
  const set = JSON.parse(readFileSync(join(env.CLAUDE_CONFIG_DIR, 'settings.json'), 'utf8'));
  ok('configurazione unita', all.config.state === 'there' && set.language === 'english' && set.hooks.PreToolUse.length > 1, JSON.stringify(all.config));
  console.log('     ' + all.config.note);
  ok('CLAUDE.md dell\'utente intatto ed elencato', readFileSync(join(env.CLAUDE_CONFIG_DIR, 'CLAUDE.md'), 'utf8') === 'mio' && /CLAUDE\.md/.test(all.config.note));
  ok('copia di settings.json', readdirSync(join(env.CLAUDE_CONFIG_DIR, 'backups')).length === 1);
  const cmds = Object.values(set.hooks).flat().flatMap((g) => g.hooks.map((h) => h.command));
  ok('nessun segnaposto rimasto', !JSON.stringify(set).includes('@@') && !readFileSync(join(env.CLAUDE_CONFIG_DIR, 'routing-read.js'), 'utf8').includes('@@'));
  // gli hook partono davvero, anche con uno spazio nel percorso. Cercano in ~/.claude: qui la cartella dell'account è un'altra
  for (const c of cmds.filter((x) => x.startsWith('node'))) { const r = spawnSync(c.replace(`${env.USERPROFILE.replaceAll('\\', '/')}/.claude`, env.CLAUDE_CONFIG_DIR.replaceAll('\\', '/')), { shell: true, env, input: '{"tool_name":"Read","tool_input":{"file_path":"x"}}', encoding: 'utf8' }); ok(`hook ${c.split('/').pop()}`, r.status === 0, r.stderr.slice(0, 300)); }
  ok('FreeLLMAPI: senza database niente chiavi', (await call('freellm_state')).keys === null);
  console.log('     ' + readFileSync(join(T, 'winget.log'), 'utf8').split('\n')[0]);
} catch (e) { bad++; console.log('NO  ' + e.stack); } finally { p.kill(); await sleep(800); try { rmSync(T, { recursive: true, force: true }); } catch { console.log('     resti in ' + T); } }
process.exit(bad ? 1 : 0);
