// Pagine della documentazione ufficiale incluse nella wiki (src/wiki/docs): le scarica se mancano.
// Non stanno nel repository perché sono contenuti di Anthropic; npm le prende prima di dev e build.
// Stesse pagine di WIKI_DOCS in src-tauri/src/lib.rs.
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'wiki', 'docs');
const pages = { commands: 'commands', 'interactive-mode': 'interactive-mode', 'cli-reference': 'cli-reference' };

mkdirSync(dir, { recursive: true });
for (const [name, page] of Object.entries(pages)) {
  const f = join(dir, `${name}.md`);
  if (existsSync(f)) continue;
  const r = await fetch(`https://code.claude.com/docs/en/${page}.md`);
  if (!r.ok) throw new Error(`wiki docs: ${page}.md → HTTP ${r.status}`);
  writeFileSync(f, await r.text());
  console.log(`wiki docs: ${name}.md downloaded`);
}
