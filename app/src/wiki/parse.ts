// Lettura della documentazione ufficiale di Claude Code (markdown di code.claude.com) per la wiki.
export type WikiTable = { head: string; cols: string[]; rows: string[][] };
export type WikiCmd = { name: string; syn: string; kind: 'cmd' | 'skill' | 'workflow'; alias: string[]; text: string; needsArg: boolean };

/** Toglie link, tag HTML e spazi doppi; i tag dentro gli span di codice restano (es. `<path>`). */
export function clean(s: string): string {
  return s
    .replace(/\[([^\]]+)\]\((?:[^()]|\([^)]*\))*\)/g, '$1')
    .split(/(`[^`]*`)/)
    .map((p, i) => (i % 2 ? p : p.replace(/<br\s*\/?>/gi, ' ').replace(/<\/?[A-Za-z][^>]*>/g, '')))
    .join('')
    .replace(/\\\|/g, '|')
    .replace(/\s+/g, ' ')
    .trim();
}

const cells = (l: string) => l.trim().replace(/^\|/, '').replace(/\|$/, '').split(/(?<!\\)\|/).map((c) => clean(c));

/** Tabelle markdown con l'intestazione (## … o <h2>…</h2>) sotto cui si trovano. */
export function tables(md: string): WikiTable[] {
  const out: WikiTable[] = [];
  const lines = md.replace(/\r/g, '').split('\n');
  let head = '';
  let cur: WikiTable | null = null;
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const h = /^#{2,4}\s+(.*)/.exec(l);
    const hh = /^<h[1-4][^>]*>\s*(.*?)\s*(?:<\/h[1-4]>)?\s*$/.exec(l);
    if (h || hh) {
      head = clean(h ? h[1] : hh![1] || (lines[i + 1] ?? ''));
      cur = null;
      continue;
    }
    if (l.startsWith('|')) {
      // prima riga: intestazioni; la seconda (| :- |) si salta
      if (!cur) { cur = { head, cols: cells(l), rows: [] }; out.push(cur); i++; continue; }
      cur.rows.push(cells(l));
    } else if (l.trim()) cur = null;
  }
  return out;
}

/** Tabella "All commands": comandi integrati, skill e workflow inclusi. */
export function commands(md: string): WikiCmd[] {
  const t = tables(md).find((x) => x.head === 'All commands');
  if (!t) return [];
  return t.rows.filter((r) => r.length >= 2 && r[0].includes('/')).map(([c, d]) => {
    const syn = c.replace(/`/g, '').trim();
    const kind = /^\*\*Skill/.test(d) ? 'skill' : /^\*\*Workflow/.test(d) ? 'workflow' : 'cmd';
    const text = d.replace(/^\*\*(Skill|Workflow)\.?\*\*\.?\s*/, '');
    const alias = [...text.matchAll(/\bAlias(?:es)?: ((?:`\/[^`]+`(?:,\s*|\s+and\s+)?)+)/g)]
      .flatMap((m) => [...m[1].matchAll(/`(\/[^`]+)`/g)].map((x) => x[1]));
    // argomento obbligatorio = <…> fuori dalle parti opzionali […]
    let req = syn;
    for (let prev = ''; prev !== req;) { prev = req; req = req.replace(/\[[^[\]]*\]/g, ''); }
    return { name: syn.split(/\s/)[0], syn, kind, alias, text, needsArg: /<[^>]+>/.test(req) };
  });
}

/** Prima frase (il punto deve stare fuori dagli span di codice e non in "e.g." / "i.e."). */
export function firstSentence(s: string): string {
  let code = false;
  for (let i = 0; i < s.length - 2; i++) {
    if (s[i] === '`') code = !code;
    if (code || s[i] !== '.' || s[i + 1] !== ' ' || !/[A-Z`*(]/.test(s[i + 2])) continue;
    if (/(e\.g|i\.e|etc|vs)$/i.test(s.slice(Math.max(0, i - 4), i))) continue;
    return s.slice(0, i + 1);
  }
  return s;
}
