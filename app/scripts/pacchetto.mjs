// Compila exe e setup senza percorsi di questo PC dentro, e si ferma se ne trova. Uso, in app/: node scripts/pacchetto.mjs
// Gli argomenti in più vanno a tauri build: pubblica.mjs passa --config src-tauri/firma.conf.json, che firma il setup per gli aggiornamenti.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const app = join(dirname(fileURLToPath(import.meta.url)), '..');
// i messaggi di errore di Rust contengono il percorso dei file: si accorcia
const flags = [[homedir(), '~'], [join(app, '..'), 'src']].map(([a, b]) => `--remap-path-prefix=${a}=${b}`);
const r = spawnSync(['npx tauri build', ...process.argv.slice(2).map((a) => `"${a}"`)].join(' '), { cwd: app, shell: true, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') } });
if (r.status) process.exit(r.status ?? 1);
const out = join(app, 'src-tauri', 'target', 'release');
const version = JSON.parse(readFileSync(join(app, 'src-tauri', 'tauri.conf.json'), 'utf8')).version;
const exe = join(out, 'claude-launcher.exe'), nsis = join(out, 'bundle', 'nsis');
const setup = readdirSync(nsis).find((f) => f.includes(`_${version}_`) && f.endsWith('-setup.exe'));
if (!setup) throw new Error('setup non trovato');
// si cerca la cartella utente, non il solo nome: un nome come «user» o «test» in un exe c'è sempre
const b = readFileSync(exe), home = homedir().split(/[\\/]/).pop().toLowerCase();
for (const enc of ['latin1', 'utf16le']) {
  const text = b.toString(enc).toLowerCase();
  // in utf16le il testo può iniziare a un byte dispari
  const all = enc === 'latin1' ? [text] : [text, b.subarray(1).toString(enc).toLowerCase()];
  for (const w of [`\\users\\${home}`, `/users/${home}`, `\\\\users\\\\${home}`]) if (all.some((x) => x.includes(w))) throw new Error(`nell'exe c'è ancora la cartella utente (${enc})`);
}
// i lavori fatti con fla sono personali: nell'exe vanno solo i file elencati in lib.rs
const jobs = join(app, '..', 'fla', 'jobs');
if (existsSync(jobs)) for (const f of readdirSync(jobs).filter((x) => x.endsWith('.json') || x.endsWith('.md'))) {
  const piece = readFileSync(join(jobs, f)).subarray(0, 120);
  if (piece.length > 40 && b.includes(piece)) throw new Error(`nell'exe c'è un lavoro di fla: ${f}`);
}
// la configurazione personale: nel setup dato a mano c'è, in quello pubblico mai
const mia = b.includes('@@HOME@@/.claude/routing-read.js');
if (mia && process.env.SENZA_CONFIGURAZIONE) throw new Error('nell\'exe c\'è la configurazione personale');
console.log(mia ? 'Con la configurazione personale: da dare a mano, non da pubblicare.' : 'Senza configurazione personale.');
console.log(exe + '\n' + join(nsis, setup));
