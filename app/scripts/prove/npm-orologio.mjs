// L'exe vero, senza finestra e su cartelle finte: Claude Code da npm, orologio di Windows sbagliato, «Apri» sulla cartella dei progetti.
// Uso, dopo node scripts/pacchetto.mjs: node scripts/prove/npm-orologio.mjs [cartella di lavoro da riusare]. La prima volta scarica due volte Claude Code (1,3 GB su disco).
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir, uptime } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const S = process.argv[2] ?? join(tmpdir(), 'prove npm'), repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// npmA: installazione normale. npmB: senza lo script d'installazione, come fa npm 12 da solo.
for (const [n, more] of [['npmA', []], ['npmB', ['--ignore-scripts']]]) if (!existsSync(join(S, n, 'claude.cmd'))) {
  mkdirSync(join(S, n), { recursive: true });
  spawnSync(`npm i -g --silent ${more.join(' ')} --prefix "${join(S, n)}" @anthropic-ai/claude-code`, { shell: true, stdio: 'inherit' });
}
// pnpm e yarn 1, senza script d'installazione; le loro cartelle globali restano qui dentro
const pn = { ...process.env, PNPM_HOME: join(S, 'pnpm'), PATH: `${join(S, 'pnpm')};${process.env.PATH}` };
for (const k of Object.keys(pn)) if (k === 'Path') delete pn[k];
if (!existsSync(join(S, 'pnpm', 'claude.cmd'))) {
  mkdirSync(join(S, 'pnpm'), { recursive: true });
  spawnSync(`npx -y pnpm@10 add -g --ignore-scripts --store-dir "${join(S, 'store')}" @anthropic-ai/claude-code`, { shell: true, stdio: 'ignore', env: pn });
}
if (!existsSync(join(S, 'yarn', 'bin', 'claude.cmd'))) spawnSync(`npx -y yarn@1 global add --ignore-engines --global-folder "${join(S, 'yarn', 'dati')}" --prefix "${join(S, 'yarn')}" --cache-folder "${join(S, 'yarn', 'cache')}" @anthropic-ai/claude-code`, { shell: true, stdio: 'ignore' });
if (!existsSync(join(S, 'fake', 'explorer.exe'))) {
  mkdirSync(join(S, 'fake'), { recursive: true });
  writeFileSync(join(S, 'fake', 'f.rs'), String.raw`// curl.exe / explorer.exe finti: curl risponde con l'ora scritta in FAKE_AHEAD, explorer annota l'argomento
fn main(){ let me=std::env::current_exe().unwrap(); let n=me.file_stem().unwrap().to_string_lossy().to_string();
 let a:Vec<String>=std::env::args().skip(1).collect();
 use std::io::Write; let mut l=std::fs::OpenOptions::new().create(true).append(true).open(std::env::var("FAKE_LOG").unwrap()).unwrap(); let _=writeln!(l,"{n} {}",a.join(" "));
 if n=="curl" { if let Ok(d)=std::fs::read_to_string(std::env::var("FAKE_DATE").unwrap()){ print!("HTTP/1.1 404 Not Found\r\nDate: {}\r\n\r\n",d.trim()); } else { std::process::exit(6) } } }
`);
  spawnSync('rustc', ['-O', '-o', join(S, 'fake', 'curl.exe'), join(S, 'fake', 'f.rs')], { stdio: 'inherit' });
  copyFileSync(join(S, 'fake', 'curl.exe'), join(S, 'fake', 'explorer.exe'));
}
let bad = 0;
const ok = (n, v, more = '') => { if (!v) bad++; console.log(`${v ? 'ok  ' : 'NO  '} ${n}${v ? '' : ' ' + more}`); };
const sys = [`${process.env.SystemRoot}\\System32`, process.env.SystemRoot, `${process.env.SystemRoot}\\System32\\WindowsPowerShell\\v1.0`];
async function app(port, fake, path, body, prep = () => {}) {
  const T = mkdtempSync(join(tmpdir(), 'npm vero-')), d = (n) => { const p = join(T, n); mkdirSync(p, { recursive: true }); return p; };
  const env = { ...process.env, CLAUDE_LAUNCHER_HOME: d('dati'), USERPROFILE: d('utente'), LOCALAPPDATA: d('utente/AppData/Local'), APPDATA: d('utente/AppData/Roaming'), CLAUDE_LAUNCHER_HIDDEN: '1', CLAUDE_LAUNCHER_TOAST_LOG: join(T, 'avvisi.txt'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`, WEBVIEW2_USER_DATA_FOLDER: d('webview'), FAKE_LOG: join(T, 'log.txt'), FAKE_DATE: join(T, 'date.txt') };
  for (const k of Object.keys(env)) if (/^CLAUDE_CODE|^CLAUDECODE|^CLAUDE_CONFIG_DIR|^path$/i.test(k)) delete env[k];
  env.PATH = [...path, ...sys].join(';');
  // i programmi finti accanto all'exe: Windows cerca prima lì
  const exe = join(d('app'), 'claude-launcher.exe'); copyFileSync(join(repo, 'app/src-tauri/target/release/claude-launcher.exe'), exe);
  if (fake) for (const n of ['curl.exe', 'explorer.exe']) copyFileSync(join(S, 'fake', n), join(T, 'app', n));
  // senza preferenze si aprirebbe la preparazione, che legge dal registro il PATH vero di questo PC
  writeFileSync(join(env.CLAUDE_LAUNCHER_HOME, 'launcher-ui.json'), '{"ui":{"prepare":"done"}}');
  prep(env, T);
  const p = spawn(exe, [], { env, stdio: 'ignore' });
  try {
    let page;
    for (let i = 0; i < 80 && !page; i++) { await sleep(250); page = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === 'page' && !/aggiorno/.test(t.url)), () => null); }
    const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => { ws.onopen = r; });
    let id = 0; const cb = {}; ws.onmessage = (m) => { const j = JSON.parse(m.data); cb[j.id]?.(j); };
    const js = (e) => new Promise((r, no) => { cb[++id] = (j) => (j.result?.exceptionDetails ? no(new Error(String(j.result.exceptionDetails.exception?.value ?? j.result.exceptionDetails.exception?.description))) : r(j.result.result.value)); ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: e, awaitPromise: true, returnByValue: true } })); });
    const call = (c, a = {}) => js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
    for (let i = 0; i < 60 && !(await js('!!window.__TAURI_INTERNALS__?.invoke && !!document.querySelector("button")')); i++) await sleep(250);
    await body({ call, js, env, T });
  } catch (e) { bad++; console.log('NO  ' + e.stack); } finally { p.kill(); await sleep(900); try { rmSync(T, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { console.log('     resti in ' + T); } }
}
const clock = (env) => join(env.CLAUDE_LAUNCHER_HOME, 'statusline', 'cache', 'clock.json');
const wait = async (f, ms = 20000) => { for (const t = Date.now(); Date.now() - t < ms; await sleep(200)) if (f()) return true; return false; };
const usage = (env, reset) => { const c = join(env.CLAUDE_LAUNCHER_HOME, 'statusline', 'cache'); mkdirSync(c, { recursive: true }); writeFileSync(join(c, 'usage.json'), JSON.stringify({ rl_at: Math.floor(Date.now() / 1000), rate_limits: { five_hour: { used_percentage: 40, resets_at: reset }, seven_day: { used_percentage: 20, resets_at: reset + 86400 } } })); };
const now = () => Math.floor(Date.now() / 1000);

let reset;
await app(9381, true, [join(S, 'npmA')], async ({ call, env, T }) => {
  const c = await call('claude_info');
  ok('npm: Claude Code trovato', /npmA.*bin\\claude\.exe$/.test(c.exe ?? '') && /^2\.1\./.test(c.version ?? ''), JSON.stringify(c));
  ok('orologio avanti di 3 ore: misurato', await wait(() => existsSync(clock(env))) && Math.abs(JSON.parse(readFileSync(clock(env), 'utf8')).ahead - 10800) < 10);
  const l = await call('plan_limits');
  ok('limiti presenti, con l\'ora dell\'orologio di Windows', l.fiveHour?.pct === 40 && Math.abs(l.fiveHour.reset - reset - 10800) < 10, JSON.stringify(l));
  const w = (await call('paths')).workspace;
  ok('la cartella dei progetti non c\'è ancora', w.startsWith(env.USERPROFILE) && !existsSync(w), w);
  await call('open_dir', { path: w });
  await wait(() => /explorer/.test(readFileSync(env.FAKE_LOG, 'utf8')), 3000);
  ok('«Apri» la crea e la apre', existsSync(w) && readFileSync(env.FAKE_LOG, 'utf8').includes(`explorer ${w}`), readFileSync(env.FAKE_LOG, 'utf8'));
  const e = await call('open_dir', { path: join(T, 'sparita') }).then(() => '', (x) => x.message);
  ok('un\'altra cartella che manca resta un errore', /non c'è/.test(e) && !existsSync(join(T, 'sparita')), e);
}, (env) => { writeFileSync(env.FAKE_DATE, new Date(Date.now() - 10800e3).toUTCString()); reset = now() - 3600; usage(env, reset); });

await app(9382, false, [join(S, 'npmB')], async ({ call, env }) => {
  const c = await call('claude_info');
  ok('npm senza script: trovato il programma vero', /claude-code-win32-x64\\claude\.exe$/.test(c.exe ?? '') && /^2\.1\./.test(c.version ?? ''), JSON.stringify(c));
  ok('server vero, orologio giusto: la misura vecchia si azzera', await wait(() => JSON.parse(readFileSync(clock(env), 'utf8')).ahead === 0), readFileSync(clock(env), 'utf8'));
}, (env) => { usage(env, now() + 3600); writeFileSync(clock(env), JSON.stringify({ ahead: 3600, boot: Math.floor(Date.now() / 1000 - uptime()) })); });

for (const [i, [n, dir]] of [['pnpm', join(S, 'pnpm')], ['yarn', join(S, 'yarn', 'bin')]].entries()) await app(9385 + i, true, [dir], async ({ call }) => {
  const c = await call('claude_info');
  ok(`${n}: Claude Code trovato`, c.exe?.toLowerCase().startsWith(join(S, n).toLowerCase()) && /^2\.1\./.test(c.version ?? ''), JSON.stringify(c));
});

await app(9383, true, [], async ({ call }) => {
  const c = await call('claude_info');
  ok('npm troppo vecchio: lo dice', c.exe === null && c.npm === true, JSON.stringify(c));
}, (env) => { const r = join(env.APPDATA, 'npm/node_modules/@anthropic-ai/claude-code'); mkdirSync(r, { recursive: true }); writeFileSync(join(r, 'package.json'), '{}'); writeFileSync(join(r, 'cli.js'), ''); });

await app(9384, true, [], async ({ call, js, env }) => {
  const c = await call('claude_info');
  ok('niente Claude Code: manca, senza parlare di npm', c.exe === null && c.npm === false, JSON.stringify(c));
  const notice = () => js(`/non è installato su questo PC/i.test(document.body.innerText)`);
  await js(`[...document.querySelectorAll('button')].find((b) => /Impostazioni/.test(b.innerText + b.ariaLabel)).click()`); await sleep(500);
  const before = await notice();
  // installato da fuori con il Node di fnm: compare tornando sul launcher
  const base = join(env.APPDATA, 'fnm', 'aliases'), link = join(base, 'default'); mkdirSync(base, { recursive: true }); symlinkSync(join(S, 'npmA'), link, 'junction');
  await js(`window.dispatchEvent(new Event('focus'))`); await sleep(4000);
  ok('installato con fnm a launcher aperto: l\'avviso sparisce', before && !(await notice()) && /fnm/.test((await call('claude_info')).exe), `${before} ${await notice()}`);
  unlinkSync(link); // solo il collegamento
});

// avvia-claude.ps1 aperto a mano, senza launcher
for (const n of ['npmA', 'npmB', 'pnpm', 'yarn/bin']) {
  const T = mkdtempSync(join(tmpdir(), 'ps1 vero-')), env = { ...process.env, USERPROFILE: T, LOCALAPPDATA: T, APPDATA: T, CLAUDE_CONFIG_DIR: T };
  for (const k of Object.keys(env)) if (/^path$/i.test(k)) delete env[k];
  env.PATH = [join(S, n), ...sys].join(';');
  const r = spawnSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(repo, 'avvia-claude.ps1'), '-WorkDir', T, '--version'], { env, encoding: 'utf8', timeout: 60000 });
  ok(`avvia-claude.ps1 a mano con ${n}`, /2\.1\.\d+ \(Claude Code\)/.test(r.stdout), (r.stdout + r.stderr).slice(-400));
  rmSync(T, { recursive: true, force: true });
}
process.exit(bad ? 1 : 0);
