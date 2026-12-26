// Pubblica una versione su GitHub. In app/:
//   node scripts/pubblica.mjs              controlli, setup firmato, prerelease (gli utenti non la vedono), verifica scaricando senza accesso
//   node scripts/pubblica.mjs --ufficiale  dopo la prova di aggiornamento: da qui ogni launcher la installa
//   node scripts/pubblica.mjs --controlla  solo i controlli, non compila e non pubblica
// Una versione difettosa non si ritira: si ripubblica il codice buono con un numero più alto.
import { spawnSync } from 'node:child_process';
import { createHash, createPublicKey, verify } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const app = join(dirname(fileURLToPath(import.meta.url)), '..'), root = join(app, '..');
const REPO = 'Pintus009/claude-launcher';
const KEY = join(homedir(), '.tauri', 'claude-launcher.key');
const stop = (t) => { console.error('FERMO: ' + t); process.exit(1); };
const run = (cmd, args, opt = {}) => {
  const r = spawnSync(cmd, args, { cwd: app, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...opt });
  if (r.status !== 0 && !opt.maybe) stop(`${cmd} ${args.join(' ')} (uscita ${r.status})`);
  return r.stdout?.trim() ?? '';
};
const text = (f) => readFileSync(join(app, f), 'utf8');
const conf = JSON.parse(text('src-tauri/tauri.conf.json')), V = conf.version, tag = `v${V}`;
const NAME = `Claude-Launcher-${V}-setup.exe`;
const url = (f, t = tag) => `https://github.com/${REPO}/releases/download/${t}/${f}`;

// ---------- firma (minisign: Ed25519 su BLAKE2b-512) ----------
const line = (s, i) => Buffer.from(Buffer.from(s, 'base64').toString('utf8').split('\n')[i], 'base64');
const pub = line(conf.plugins.updater.pubkey, 1); // 2 byte algoritmo, 8 id, 32 chiave
const pubKey = createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x: pub.subarray(10).toString('base64url') }, format: 'jwk' });
function checkSignature(file, sig) {
  const s = line(sig, 1), all = line(sig, 3), note = Buffer.from(sig, 'base64').toString('utf8').split('\n')[2].replace(/^trusted comment: /, '').replace(/\r$/, '');
  if (!s.subarray(2, 10).equals(pub.subarray(2, 10))) stop('il setup è firmato con una chiave diversa da quella nell\'app: nessuno riuscirebbe ad aggiornarsi');
  if (!verify(null, createHash('blake2b512').update(file).digest(), pubKey, s.subarray(10))) stop('firma del setup non valida');
  if (!verify(null, Buffer.concat([s.subarray(10), Buffer.from(note)]), pubKey, all)) stop('firma del commento non valida');
  if (!note.split('\t').includes(`version:${V}`)) stop(`la firma non dice la versione ${V}: ${note}`);
}
const sha = (b) => createHash('sha256').update(b).digest('hex');
/** Come la vede un utente: senza accesso a GitHub. */
async function get(u) {
  const r = await fetch(u, { redirect: 'follow', headers: { 'cache-control': 'no-cache' } });
  if (!r.ok) stop(`${u} risponde ${r.status}`);
  return Buffer.from(await r.arrayBuffer());
}
async function checkOnline(latest) {
  const j = JSON.parse(await get(latest)), w = j.platforms?.['windows-x86_64'];
  if (j.version !== V) stop(`latest.json dice ${j.version}, non ${V}`);
  if (w?.url !== url(NAME)) stop('latest.json punta a un altro file: ' + w?.url);
  const b = await get(w.url);
  checkSignature(b, w.signature);
  const sums = (await get(url('SHA256SUMS.txt'))).toString();
  if (!sums.includes(`${sha(b)}  ${NAME}`)) stop('SHA256SUMS.txt non corrisponde al setup');
}

// ---------- ufficiale ----------
if (process.argv.includes('--ufficiale')) {
  await checkOnline(url('latest.json'));
  run('gh', ['release', 'edit', tag, '--repo', REPO, '--prerelease=false', '--latest']);
  await new Promise((r) => setTimeout(r, 5000));
  await checkOnline(conf.plugins.updater.endpoints[0]);
  console.log(`La ${V} è ufficiale: i launcher la installano entro un giorno, alla prima apertura.`);
  process.exit(0);
}

// ---------- controlli ----------
const ver = (f, re) => re.exec(text(f))?.[1];
const lock = JSON.parse(text('package-lock.json'));
const versions = {
  'package.json': JSON.parse(text('package.json')).version, 'package-lock.json': lock.version, 'package-lock.json, radice': lock.packages[''].version,
  'Cargo.toml': ver('src-tauri/Cargo.toml', /^version = "(.+?)"/m), 'Cargo.lock': ver('src-tauri/Cargo.lock', /name = "claude-launcher"\r?\nversion = "(.+?)"/),
  'stato/Cargo.toml': ver('src-tauri/stato/Cargo.toml', /^version = "(.+?)"/m), 'stato/Cargo.lock': ver('src-tauri/stato/Cargo.lock', /name = "claude-stato"\r?\nversion = "(.+?)"/),
  'schermo/Cargo.toml': ver('src-tauri/schermo/Cargo.toml', /^version = "(.+?)"/m), 'schermo/Cargo.lock': ver('src-tauri/schermo/Cargo.lock', /name = "claude-schermo"\r?\nversion = "(.+?)"/),
};
for (const [f, v] of Object.entries(versions)) if (v !== V) stop(`${f} dice ${v}, tauri.conf.json dice ${V}`);
// con questi il setup ritrova la cartella già installata: cambiarli lascerebbe due copie
if (conf.productName !== 'Claude Launcher' || conf.identifier !== 'it.mattia.claude-launcher' || conf.bundle.publisher) stop('productName, identifier e publisher non si cambiano');
if (conf.plugins.updater.endpoints[0] !== `https://github.com/${REPO}/releases/latest/download/latest.json`) stop('indirizzo degli aggiornamenti cambiato');
if (!existsSync(KEY)) stop('manca la chiave di firma ' + KEY);
const notes = join(root, 'setup', 'github', `note-${V}.md`);
if (!existsSync(notes)) stop('mancano le note: ' + notes);
if (!/noreply\.github\.com$/.test(run('git', ['config', 'user.email']))) stop('git userebbe un\'email personale');
run('npx', ['tsc', '--noEmit'], { shell: true });
run('node', ['scripts/contrasto.mjs']);
run('cargo', ['test', '--lib'], { cwd: join(app, 'src-tauri') });
run('cargo', ['test'], { cwd: join(app, 'src-tauri', 'schermo') });
run('node', ['scripts/licenze.mjs']); // se cambia un file, il controllo qui sotto se ne accorge
const dirty = run('git', ['status', '--porcelain'], { cwd: root });
if (process.argv.includes('--controlla')) { console.log(`Controlli della ${V} riusciti.${dirty ? ' Ci sono modifiche fuori da git.' : ''}`); process.exit(0); }
if (dirty) stop('ci sono modifiche fuori da git:\n' + dirty);
run('git', ['fetch', 'origin'], { cwd: root });
if (run('git', ['rev-parse', 'HEAD'], { cwd: root }) !== run('git', ['rev-parse', 'origin/main'], { cwd: root })) stop('main su GitHub non è questo commit: prima git push');
if (run('gh', ['release', 'view', tag, '--repo', REPO, '--json', 'tagName'], { maybe: true, stdio: ['ignore', 'pipe', 'ignore'] })) stop(`la ${tag} c'è già: serve un numero nuovo`);

// ---------- setup firmato ----------
run('node', ['scripts/pacchetto.mjs', '--ci', '--config', 'src-tauri/firma.conf.json'], { stdio: 'inherit', env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: KEY, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '', SENZA_CONFIGURAZIONE: '1' } });
const built = join(app, 'src-tauri', 'target', 'release', 'bundle', 'nsis', `Claude Launcher_${V}_x64-setup.exe`);
const setup = readFileSync(built), signature = readFileSync(built + '.sig', 'utf8').trim();
checkSignature(setup, signature);
const out = join(root, 'setup', 'github', tag);
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
copyFileSync(built, join(out, NAME));
writeFileSync(join(out, NAME + '.sig'), signature);
writeFileSync(join(out, 'SHA256SUMS.txt'), `${sha(setup)}  ${NAME}\n`);
writeFileSync(join(out, 'latest.json'), JSON.stringify({ version: V, pub_date: new Date().toISOString(), platforms: { 'windows-x86_64': { url: url(NAME), signature } } }, null, 2) + '\n');

// ---------- prerelease ----------
run('gh', ['release', 'create', tag, ...[NAME, NAME + '.sig', 'latest.json', 'SHA256SUMS.txt'].map((f) => join(out, f)), '--repo', REPO, '--target', run('git', ['rev-parse', 'HEAD'], { cwd: root }), '--title', `Claude Launcher ${V}`, '--notes-file', notes, '--prerelease'], { stdio: 'inherit' });
await checkOnline(url('latest.json'));
console.log(`La ${V} è su GitHub come prerelease, scaricata e verificata. Provala, poi: node scripts/pubblica.mjs --ufficiale`);
