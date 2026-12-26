// Scrive src-tauri/THIRD-PARTY.txt: licenze di ciò che finisce nell'exe (npm, Rust, carattere Archivo, icone Phosphor). Uso, in app/: node scripts/licenze.mjs
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const app = join(dirname(fileURLToPath(import.meta.url)), '..');
const TARGET = 'x86_64-pc-windows-msvc';
/** Testi di licenza e avvisi di un pacchetto. */
const texts = (dir) => (existsSync(dir) ? readdirSync(dir, { withFileTypes: true }) : []).filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright|unlicense)/i.test(f.name)).map((f) => f.name).sort()
  .map((f) => readFileSync(join(dir, f), 'utf8').replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').trim()).filter(Boolean);
const found = new Map();
const add = (name, version, license, url, dir) => found.set(`${name} ${version}`, { license: license || 'see text', url: url || '', texts: texts(dir) });

// npm: solo le dipendenze che vanno nella pagina, non gli strumenti
const lock = JSON.parse(readFileSync(join(app, 'package-lock.json'), 'utf8')).packages;
for (const [path, p] of Object.entries(lock)) {
  if (!path || p.dev || p.devOptional || p.optional || !existsSync(join(app, path))) continue;
  const j = JSON.parse(readFileSync(join(app, path, 'package.json'), 'utf8'));
  // solo tipi di TypeScript: non lasciano niente nel codice compilato
  if (j.name.startsWith('@types/') || j.name === 'csstype') continue;
  add(j.name, j.version, typeof j.license === 'string' ? j.license : j.license?.type, (j.repository?.url ?? j.repository ?? j.homepage ?? '').toString().replace(/^git\+/, ''), join(app, path));
}

// Rust: dipendenze normali per Windows, del launcher, della barra di stato e del controllo del PC
for (const manifest of ['src-tauri/Cargo.toml', 'src-tauri/stato/Cargo.toml', 'src-tauri/schermo/Cargo.toml']) {
  const r = spawnSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET, '--manifest-path', join(app, manifest)], { encoding: 'utf8', maxBuffer: 1 << 28 });
  if (r.status) throw new Error(r.stderr || 'cargo metadata non riuscito');
  const m = JSON.parse(r.stdout), pkg = new Map(m.packages.map((p) => [p.id, p])), node = new Map(m.resolve.nodes.map((n) => [n.id, n]));
  const seen = new Set(), todo = [m.resolve.root];
  while (todo.length) {
    const id = todo.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const d of node.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) todo.push(d.pkg);
  }
  for (const id of seen) {
    const p = pkg.get(id);
    if (p.source) add(p.name, p.version, p.license, p.repository ?? `https://crates.io/crates/${p.name}`, dirname(p.manifest_path));
  }
}
found.set('Archivo (font)', { license: 'OFL-1.1', url: 'https://github.com/Omnibus-Type/Archivo', texts: [readFileSync(join(app, 'src/fonts/OFL.txt'), 'utf8').replace(/\r\n?/g, '\n').trim()] });
found.set('Phosphor Icons', { license: 'MIT', url: 'https://github.com/phosphor-icons/core', texts: [readFileSync(join(app, 'src/icone/PHOSPHOR-LICENSE.txt'), 'utf8').replace(/\r\n?/g, '\n').trim()] });

const names = [...found.keys()].sort((a, b) => a.localeCompare(b, 'en'));
// lo stesso testo si scrive una volta sola, con i nomi di chi lo usa
const byText = new Map();
for (const n of names) for (const t of found.get(n).texts) byText.set(t, [...(byText.get(t) ?? []), n]);
const line = '='.repeat(78);
const out = ['Claude Launcher: third-party software and fonts', '', 'Claude Launcher itself is under the MIT License. It contains the components listed here, each under its own license.', 'Source code of every component, including those under MPL-2.0, is available unmodified at the address next to it.', '',
  ...names.map((n) => `- ${n}: ${found.get(n).license}${found.get(n).url ? ` (${found.get(n).url})` : ''}`), '',
  ...[...byText].flatMap(([t, who]) => [line, who.join(', '), line, '', t, '']), ''].join('\n');
writeFileSync(join(app, 'src-tauri', 'THIRD-PARTY.txt'), out);
const bare = names.filter((n) => !found.get(n).texts.length);
console.log(`${names.length} componenti, ${byText.size} testi, ${Math.round(out.length / 1024)} KB`);
console.log(`licenze: ${[...new Set(names.map((n) => found.get(n).license))].sort().join(' | ')}`);
if (bare.length) console.log(`senza testo nel pacchetto (${bare.length}): ${bare.map((n) => `${n} [${found.get(n).license}]`).join(', ')}`);
