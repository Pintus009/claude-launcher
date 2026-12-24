// Prepara configurazione/ (fuori da git): le regole, gli hook e le skill personali che «Prepara questo PC» può mettere su un altro PC.
// Prende solo i file elencati qui, cambia i percorsi in segnaposto (li riempie prepara.rs) e si ferma se trova segreti o la cartella utente.
// Uso, in app/: node scripts/configurazione.mjs
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const from = join(homedir(), '.claude'), to = join(root, 'configurazione');
const { redact, isSecretFile } = createRequire(import.meta.url)(join(root, 'fla', 'freellm', 'common.js'));

const FILES = ['CLAUDE.md', 'ROUTING.md', 'RTK.md', 'TOKENS.md', 'SKILLS.md', 'UI.md', 'routing-read.js', 'note-load.js', 'skill-manager.js', 'gemini-ask.js', 'freellm/common.js', 'agents/investigator.md'];
const DIRS = ['skills/interfacce']; // delega la porta già il plugin di fla
const HOOKS = ['rtk hook claude', 'skill-manager.js', 'routing-read.js', 'note-load.js']; // quello di fla lo collega il launcher
const KEYS = ['language', 'outputStyle', 'effortLevel'];
const ENV = ['ENABLE_TOOL_SEARCH', 'MCP_TIMEOUT', 'CLAUDE_AUTOCOMPACT_PCT_OVERRIDE', 'BASH_MAX_OUTPUT_LENGTH', 'MAX_MCP_OUTPUT_TOKENS'];

const walk = (d) => readdirSync(join(from, d)).flatMap((n) => (statSync(join(from, d, n)).isDirectory() ? walk(`${d}/${n}`) : [`${d}/${n}`]));
const any = (p) => p.split(/[\\/]/).map((s) => s.replace(/[.*+?^${}()|[\]]/g, '\\$&')).join('(?:/|\\\\{1,2})');
const rules = [[join(root, 'fla'), '@@FLA@@'], ['C:\\Program Files\\OpenPencil\\OpenPencil.exe', '@@OPENPENCIL@@'], [homedir(), '@@HOME@@']].map(([p, m]) => [new RegExp(any(p), 'gi'), m]);
const portable = (t) => rules.reduce((s, [re, m]) => s.replace(re, m), t.replaceAll('\r\n', '\n'));

const s = JSON.parse(readFileSync(join(from, 'settings.json'), 'utf8'));
const pick = (o, keys) => Object.fromEntries(keys.filter((k) => o?.[k] !== undefined).map((k) => [k, o[k]]));
const hooks = {};
for (const [event, groups] of Object.entries(s.hooks ?? {})) {
  const keep = groups.map((g) => ({ ...g, hooks: g.hooks.filter((h) => HOOKS.some((x) => (h.command ?? '').includes(x))).map((h) => ({ ...h, command: h.command.replace(/^node (\S+\.js)/, 'node "$1"') })) })) // tra virgolette: il nome utente può avere spazi
   .filter((g) => g.hooks.length);
  if (keep.length) hooks[event] = keep;
}
const out = { 'settings.json': JSON.stringify({ ...pick(s, KEYS), env: pick(s.env, ENV), permissions: { deny: s.permissions?.deny ?? [] }, hooks }, null, 2) + '\n' };
for (const f of [...FILES, ...DIRS.flatMap(walk)]) out[f] = readFileSync(join(from, f), 'utf8');

// senza fla l'hook di ROUTING.md bloccherebbe le letture lunghe senza un'alternativa
const guard = "if (!fs.existsSync(path.join(FLA, 'fla.py'))) process.exit(0); // fla spento su questo PC\n";
const at = out['routing-read.js'].match(/^const FLA = .*\r?\n/m);
if (!at) throw new Error('routing-read.js: manca la riga «const FLA»');
out['routing-read.js'] = out['routing-read.js'].replace(at[0], () => at[0] + guard);

const user = homedir().split(/[\\/]/).pop().toLowerCase(), bad = [];
for (const f in out) {
  out[f] = portable(out[f]);
  const low = out[f].toLowerCase();
  if (isSecretFile(f)) bad.push(`${f}: è un file con segreti`);
  if (low.includes(user)) bad.push(`${f}: contiene ancora il nome utente`);
  if (/[\w.+-]+@[\w-]+\.(com|it|net|org)\b/i.test(out[f])) bad.push(`${f}: contiene un indirizzo email`);
  const a = out[f].split('\n'), b = redact(out[f]).split('\n');
  a.forEach((l, i) => { if (l !== b[i] && !/^\s*"[A-Z_]+": "\d{1,9}",?$/.test(l)) bad.push(`${f}:${i + 1}: sembra un segreto`); });
}
if (bad.length) { console.error('FERMO: configurazione non preparata\n' + bad.join('\n')); process.exit(1); }
if (existsSync(to)) rmSync(to, { recursive: true });
for (const f in out) { mkdirSync(dirname(join(to, f)), { recursive: true }); writeFileSync(join(to, f), out[f]); }
console.log(`${Object.keys(out).length} file in configurazione/`);
